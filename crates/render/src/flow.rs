//! Keeps the small simulations in `flow.wgsl` going.
use wgpu as g;

const FORMAT: g::TextureFormat = g::TextureFormat::Rgba16Float;
/// The gas of a fire: 24 cells for each block, four blocks wide.
const GAS: [u32; 3] = [96, 40, 96];
/// Lava and water: 32 cells for each block, 16 blocks wide.
const SHEET: u32 = 512;
const LEVELS: u32 = 7;
/// How often the gas evens out its pressure in each step.
const PRESSES: usize = 12;
const STEP: f32 = 1. / 60.;

/// What the picture needs in this frame.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Wanted {
    pub fire: bool,
    pub lava: bool,
    pub water: bool,
}

/// The compiled steps of one shader pack.
pub struct Stages {
    layout: g::BindGroupLayout,
    fire: [g::ComputePipeline; 4],
    lava: [g::ComputePipeline; 2],
    water: g::ComputePipeline,
    halve: g::ComputePipeline,
}
impl Stages {
    pub fn new(device: &g::Device, module: &g::ShaderModule) -> Self {
        let entry = |binding, ty| g::BindGroupLayoutEntry {
            binding,
            visibility: g::ShaderStages::COMPUTE,
            ty,
            count: None,
        };
        let uniform = g::BindingType::Buffer {
            ty: g::BufferBindingType::Uniform,
            has_dynamic_offset: false,
            min_binding_size: None,
        };
        let read = |view_dimension| g::BindingType::Texture {
            sample_type: g::TextureSampleType::Float { filterable: true },
            view_dimension,
            multisampled: false,
        };
        let write = |view_dimension| g::BindingType::StorageTexture {
            access: g::StorageTextureAccess::WriteOnly,
            format: FORMAT,
            view_dimension,
        };
        let (flat, deep) = (g::TextureViewDimension::D2, g::TextureViewDimension::D3);
        let group = |entries: &[g::BindGroupLayoutEntry]| {
            device.create_bind_group_layout(&g::BindGroupLayoutDescriptor {
                label: Some("flow"),
                entries,
            })
        };
        let world = group(&[entry(0, uniform), entry(1, uniform)]);
        let layout = group(&[
            entry(0, g::BindingType::Sampler(g::SamplerBindingType::Filtering)),
            entry(1, read(deep)),
            entry(2, read(deep)),
            entry(3, read(flat)),
            entry(4, write(deep)),
            entry(5, write(flat)),
        ]);
        let whole = device.create_pipeline_layout(&g::PipelineLayoutDescriptor {
            label: Some("flow"),
            bind_group_layouts: &[Some(&world), Some(&layout)],
            immediate_size: 0,
        });
        let stage = |entry: &str| {
            device.create_compute_pipeline(&g::ComputePipelineDescriptor {
                label: Some(entry),
                layout: Some(&whole),
                module,
                entry_point: Some(entry),
                compilation_options: Default::default(),
                cache: None,
            })
        };
        Self {
            fire: ["fire_move", "fire_pile", "fire_press", "fire_join"].map(stage),
            lava: ["lava_move", "lava_face"].map(stage),
            water: stage("water_face"),
            halve: stage("halve"),
            layout,
        }
    }
}

pub struct Flow {
    device: g::Device,
    /// Blends across the seam.
    pub again: g::Sampler,
    gas: [g::TextureView; 2],
    push: [g::TextureView; 2],
    molten: [g::TextureView; 2],
    /// Lava and water, as `fluids.wgsl` wants them, and each at all its sizes.
    pub sheets: g::TextureView,
    lava: Vec<g::TextureView>,
    water: Vec<g::TextureView>,
    /// Stand in for what a step doesn't use.
    nothing: [g::TextureView; 4],
    /// Time that hasn't been simulated yet, and what has started.
    owed: f32,
    began: Wanted,
    turn: usize,
}
fn picture(device: &g::Device, size: [u32; 3], levels: u32, deep: bool) -> g::Texture {
    device.create_texture(&g::TextureDescriptor {
        label: Some("flow"),
        size: g::Extent3d {
            width: size[0],
            height: size[1],
            depth_or_array_layers: size[2],
        },
        mip_level_count: levels,
        sample_count: 1,
        dimension: if deep {
            g::TextureDimension::D3
        } else {
            g::TextureDimension::D2
        },
        format: FORMAT,
        usage: g::TextureUsages::TEXTURE_BINDING | g::TextureUsages::STORAGE_BINDING,
        texture_binding_view_dimension: None,
        view_formats: &[],
    })
}
/// One layer at each of its sizes.
fn sheet(of: &g::Texture, layer: u32) -> Vec<g::TextureView> {
    let level = |base_mip_level| {
        of.create_view(&g::TextureViewDescriptor {
            dimension: Some(g::TextureViewDimension::D2),
            base_mip_level,
            mip_level_count: Some(1),
            base_array_layer: layer,
            array_layer_count: Some(1),
            ..Default::default()
        })
    };
    (0..LEVELS).map(level).collect()
}
impl Flow {
    pub fn new(device: &g::Device) -> Self {
        let new = |size: [u32; 3]| {
            let deep = size[2] > 1;
            picture(device, size, 1, deep).create_view(&Default::default())
        };
        let both = picture(device, [SHEET, SHEET, 2], LEVELS, false);
        let tiny = |deep| picture(device, [1; 3], 1, deep).create_view(&Default::default());
        Self {
            again: device.create_sampler(&g::SamplerDescriptor {
                address_mode_u: g::AddressMode::Repeat,
                address_mode_v: g::AddressMode::Repeat,
                address_mode_w: g::AddressMode::Repeat,
                mag_filter: g::FilterMode::Linear,
                min_filter: g::FilterMode::Linear,
                mipmap_filter: g::MipmapFilterMode::Linear,
                ..Default::default()
            }),
            gas: [new(GAS), new(GAS)],
            push: [new(GAS), new(GAS)],
            molten: [new([SHEET, SHEET, 1]), new([SHEET, SHEET, 1])],
            sheets: both.create_view(&Default::default()),
            lava: sheet(&both, 0),
            water: sheet(&both, 1),
            nothing: [tiny(true), tiny(true), tiny(false), tiny(false)],
            owed: 0.,
            began: Wanted::default(),
            turn: 0,
            device: device.clone(),
        }
    }
    /// Speed and heat of a fire.
    pub fn gas(&self) -> &g::TextureView {
        &self.gas[0]
    }

    pub fn run(
        &mut self,
        encoder: &mut g::CommandEncoder,
        stages: &Stages,
        [frame, settings]: [&g::Buffer; 2],
        wanted: Wanted,
        passed: f32,
    ) {
        if wanted == Wanted::default() {
            return;
        }
        self.owed = (self.owed + passed).min(3. * STEP);
        let steps = (self.owed / STEP).floor();
        self.owed -= steps * STEP;
        // Something that just came into view has been going for a while.
        let steps = |began: bool, first: usize| if began { steps as usize } else { first };
        let world = self.device.create_bind_group(&g::BindGroupDescriptor {
            label: Some("flow"),
            layout: &stages.water.get_bind_group_layout(0),
            entries: &[
                g::BindGroupEntry {
                    binding: 0,
                    resource: frame.as_entire_binding(),
                },
                g::BindGroupEntry {
                    binding: 1,
                    resource: settings.as_entire_binding(),
                },
            ],
        });
        let mut pass = encoder.begin_compute_pass(&g::ComputePassDescriptor {
            label: Some("flow"),
            timestamp_writes: None,
        });
        pass.set_bind_group(0, &world, &[]);
        let [gas, push, flat, _] = &self.nothing;
        let [_, spare, _, page] = &self.nothing;
        // Reads gas, pressure and a sheet, and writes a volume or a sheet.
        let group = |reads: [Option<&g::TextureView>; 3], writes: [Option<&g::TextureView>; 2]| {
            let views = [
                reads[0].unwrap_or(gas),
                reads[1].unwrap_or(if writes[0].is_some() { push } else { gas }),
                reads[2].unwrap_or(flat),
                writes[0].unwrap_or(spare),
                writes[1].unwrap_or(page),
            ];
            let mut entries = vec![g::BindGroupEntry {
                binding: 0,
                resource: g::BindingResource::Sampler(&self.again),
            }];
            entries.extend((1..).zip(views).map(|(binding, v)| g::BindGroupEntry {
                binding,
                resource: g::BindingResource::TextureView(v),
            }));
            self.device.create_bind_group(&g::BindGroupDescriptor {
                label: Some("flow"),
                layout: &stages.layout,
                entries: &entries,
            })
        };
        let mut go = |stage: &g::ComputePipeline, group: &g::BindGroup, size: [u32; 3]| {
            pass.set_pipeline(stage);
            pass.set_bind_group(1, group, &[]);
            pass.dispatch_workgroups(size[0], size[1], size[2]);
        };
        if wanted.fire {
            let size = GAS.map(|n| n / 4);
            let [a, b] = [&self.gas[0], &self.gas[1]];
            let [p, q] = [&self.push[0], &self.push[1]];
            let [shift, pile, press, join] = &stages.fire;
            let moves = group([Some(a), None, None], [Some(b), None]);
            let piles = group([Some(b), Some(p), None], [Some(q), None]);
            let there = group([Some(b), Some(q), None], [Some(p), None]);
            let back = group([Some(b), Some(p), None], [Some(q), None]);
            let joins = group([Some(b), Some(p), None], [Some(a), None]);
            for _ in 0..steps(self.began.fire, 40) {
                go(shift, &moves, size);
                go(pile, &piles, size);
                // An odd number of times, so that the last result is in `p`.
                for i in 0..=PRESSES {
                    go(press, if i % 2 == 0 { &there } else { &back }, size);
                }
                go(join, &joins, size);
            }
        }
        let halve = |go: &mut dyn FnMut(&g::ComputePipeline, &g::BindGroup, [u32; 3]),
                     of: &[g::TextureView]| {
            for (i, pair) in (1..).zip(of.windows(2)) {
                let n = (SHEET >> i).div_ceil(8);
                let step = group([None, None, Some(&pair[0])], [None, Some(&pair[1])]);
                go(&stages.halve, &step, [n, n, 1]);
            }
        };
        let size = [SHEET / 8, SHEET / 8, 1];
        if wanted.lava {
            let [a, b] = [&self.molten[0], &self.molten[1]];
            let ways = [
                group([None, None, Some(a)], [None, Some(b)]),
                group([None, None, Some(b)], [None, Some(a)]),
            ];
            let count = steps(self.began.lava, 240);
            for _ in 0..count {
                go(&stages.lava[0], &ways[self.turn], size);
                self.turn = 1 - self.turn;
            }
            if count > 0 {
                let from = &self.molten[self.turn];
                let face = group([None, None, Some(from)], [None, Some(&self.lava[0])]);
                go(&stages.lava[1], &face, size);
                halve(&mut go, &self.lava);
            }
        }
        if wanted.water {
            let face = group([None; 3], [None, Some(&self.water[0])]);
            go(&stages.water, &face, size);
            halve(&mut go, &self.water);
        }
        self.began = Wanted {
            fire: self.began.fire || wanted.fire,
            lava: self.began.lava || wanted.lava,
            water: self.began.water || wanted.water,
        };
    }
}
