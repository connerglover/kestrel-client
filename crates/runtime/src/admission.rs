use crate::{Capability, Error, MAX_MEMORY_BYTES, MAX_MODULE_BYTES, Plugin};
use wasmi::{
    CompilationMode, Config, EnforcedLimits, Engine, ExternType, Linker, Module, Mutability, Store,
    StoreLimitsBuilder, ValType,
};
use wasmparser::{Parser, Payload};

const TABLE_ELEMENTS: usize = 1024;
const MAX_PAGES: u64 = (MAX_MEMORY_BYTES / 65536) as u64;

impl From<wasmparser::BinaryReaderError> for Error {
    fn from(_: wasmparser::BinaryReaderError) -> Self {
        Self::InvalidModule
    }
}

// Inspect declarations before compiling. Hidden memories and tables count too.
// Wasmi then validates every instruction, including unreachable functions.
fn preflight(bytes: &[u8]) -> Result<(), Error> {
    if bytes.len() > MAX_MODULE_BYTES {
        return Err(Error::Limit);
    }
    if !Parser::is_core_wasm(bytes) {
        return Err(Error::InvalidModule);
    }
    for section in Parser::new(0).parse_all(bytes) {
        match section? {
            Payload::ImportSection(s) if s.count() > 0 => return Err(Error::Forbidden),
            Payload::StartSection { .. } => return Err(Error::Forbidden),
            Payload::MemorySection(s) => {
                if s.count() > 1 {
                    return Err(Error::Limit);
                }
                for entry in s {
                    let m = entry?;
                    if m.shared
                        || m.memory64
                        || m.page_size_log2.is_some()
                        || m.initial > MAX_PAGES
                        || m.maximum.is_none_or(|n| n > MAX_PAGES)
                    {
                        return Err(Error::Limit);
                    }
                }
            }
            Payload::TableSection(s) => {
                if s.count() > 1 {
                    return Err(Error::Limit);
                }
                for entry in s {
                    let t = entry?.ty;
                    if t.shared
                        || t.table64
                        || t.initial > TABLE_ELEMENTS as u64
                        || t.maximum.is_none_or(|n| n > TABLE_ELEMENTS as u64)
                    {
                        return Err(Error::Limit);
                    }
                }
            }
            Payload::FunctionSection(s) if s.count() > 512 => return Err(Error::Limit),
            Payload::GlobalSection(s) if s.count() > 64 => return Err(Error::Limit),
            Payload::TypeSection(s) if s.count() > 128 => return Err(Error::Limit),
            Payload::ExportSection(s) if s.count() > 4 => return Err(Error::Abi),
            Payload::CodeSectionEntry(body) => {
                let mut locals = 0u32;
                for local in body.get_locals_reader()? {
                    locals = locals.saturating_add(local?.0);
                    if locals > 1024 {
                        return Err(Error::Limit);
                    }
                }
            }
            _ => {}
        }
    }
    Ok(())
}

// Compile and check the exact entry ABI without creating a store or instance.
// Installation stops here. Activation repeats validation on its own pinned bytes.
pub(super) fn compile(bytes: &[u8], capability: Capability) -> Result<(Engine, Module), Error> {
    preflight(bytes)?;
    let mut config = Config::default();
    config
        .allow_start_fn(false)
        .consume_fuel(true)
        .ignore_custom_sections(true)
        .compilation_mode(CompilationMode::Eager)
        .enforced_limits(EnforcedLimits::strict())
        .wasm_multi_memory(false)
        .set_max_recursion_depth(64)
        .set_max_stack_height(256 * 1024);
    let engine = Engine::new(&config);
    let module = Module::new(&engine, bytes).map_err(|_| Error::InvalidModule)?;
    let mut found = false;
    for export in module.exports() {
        match (export.name(), export.ty()) {
            ("memory", ExternType::Memory(_)) => {}
            ("__data_end" | "__heap_base", ExternType::Global(g))
                if g.mutability() == Mutability::Const && g.content() == ValType::I32 => {}
            (name, ExternType::Func(ty))
                if name == capability.entry()
                    && ty.params() == [ValType::I32]
                    && ty.results() == [ValType::I32] =>
            {
                found = true
            }
            _ => return Err(Error::Abi),
        }
    }
    if !found {
        return Err(Error::Abi);
    }
    Ok((engine, module))
}

pub(super) fn load(bytes: &[u8], capability: Capability) -> Result<Plugin, Error> {
    let (engine, module) = compile(bytes, capability)?;
    let limits = StoreLimitsBuilder::new()
        .memory_size(MAX_MEMORY_BYTES)
        .memories(1)
        .tables(1)
        .table_elements(TABLE_ELEMENTS)
        .instances(1)
        .trap_on_grow_failure(true)
        .build();
    let mut store = Store::new(&engine, limits);
    store.limiter(|limits| limits);
    let instance = Linker::new(&engine)
        .instantiate_and_start(&mut store, &module)
        .map_err(|_| Error::InvalidModule)?;
    let entry = instance
        .get_typed_func(&store, capability.entry())
        .map_err(|_| Error::Abi)?;
    Ok(Plugin {
        capability,
        entry,
        store,
        suspended: false,
    })
}
