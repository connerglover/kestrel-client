// SPDX-License-Identifier: GPL-3.0-only
//! Import-free interpreter for the two reviewed Kestrel v1 display modules.
//!
//! The supervisor must authorize both the module bytes and the display kind.
//! This layer limits individual calls. It does not isolate the worker process
//! or enforce its wall time, event rate or aggregate resource budgets.

#![forbid(unsafe_code)]

use std::fmt;
use wasmi::{
    CompilationMode, Config, EnforcedLimits, Engine, ExternType, Instance, Module, Mutability,
    Store, StoreLimits, StoreLimitsBuilder, TrapCode, TypedFunc, ValType,
};
use wasmparser::{Parser, Payload};

const ENTRY: &str = "kestrel_v1";
const MODULE_BYTES: usize = 2 * 1024 * 1024;
const MEMORY_PAGES: usize = 64;
const TABLE_ELEMENTS: usize = 256;
const CALL_FUEL: u64 = 50_000;

/// Single capability selected by the host for this instance.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Kind {
    Fps,
    Actions,
}

/// Keep guest-supplied names, bytes and runtime diagnostics out of host logs.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Error {
    InvalidModule,
    Limit,
    Interface,
    InvalidActions,
    Fuel,
    Trap,
    InvalidReply,
    Suspended,
}

impl fmt::Display for Error {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(match self {
            Self::InvalidModule => "invalid or unsupported Wasm module",
            Self::Limit => "display module exceeds admission limits",
            Self::Interface => "unsupported Kestrel v1 interface",
            Self::InvalidActions => "unrecognized logical action bits",
            Self::Fuel => "display module ran out of fuel",
            Self::Trap => "display module trapped",
            Self::InvalidReply => "display binding did not match the authorized input",
            Self::Suspended => "display module suspended",
        })
    }
}

impl std::error::Error for Error {}

// Bound declared resources before Wasmi translates functions or allocates an
// instance. Module::new still performs complete Wasm validation afterwards.
fn preflight(bytes: &[u8]) -> Result<(), Error> {
    if bytes.len() > MODULE_BYTES {
        return Err(Error::Limit);
    }
    for payload in Parser::new(0).parse_all(bytes) {
        match payload.map_err(|_| Error::InvalidModule)? {
            Payload::StartSection { .. } => return Err(Error::Interface),
            Payload::ImportSection(s) if s.count() != 0 => return Err(Error::Interface),
            Payload::TypeSection(s) if s.count() > 1024 => return Err(Error::Limit),
            Payload::FunctionSection(s) if s.count() > 1024 => return Err(Error::Limit),
            Payload::GlobalSection(s) if s.count() > 64 => return Err(Error::Limit),
            Payload::ExportSection(s) if s.count() > 4 => return Err(Error::Interface),
            Payload::MemorySection(s) => {
                if s.count() > 1 {
                    return Err(Error::Limit);
                }
                for item in s {
                    let ty = item.map_err(|_| Error::InvalidModule)?;
                    if ty.memory64 || ty.shared || ty.page_size_log2.is_some() {
                        return Err(Error::Interface);
                    }
                    if ty.initial > MEMORY_PAGES as u64
                        || ty.maximum.is_some_and(|n| n > MEMORY_PAGES as u64)
                    {
                        return Err(Error::Limit);
                    }
                }
            }
            Payload::TableSection(s) => {
                if s.count() > 1 {
                    return Err(Error::Limit);
                }
                for item in s {
                    let ty = item.map_err(|_| Error::InvalidModule)?.ty;
                    if ty.table64 || ty.shared {
                        return Err(Error::Interface);
                    }
                    if ty.initial > TABLE_ELEMENTS as u64
                        || ty.maximum.is_some_and(|n| n > TABLE_ELEMENTS as u64)
                    {
                        return Err(Error::Limit);
                    }
                }
            }
            _ => {}
        }
    }
    Ok(())
}

fn check_exports(module: &Module) -> Result<(), Error> {
    let mut found = false;
    for export in module.exports() {
        match (export.name(), export.ty()) {
            (ENTRY, ExternType::Func(ty))
                if ty.params() == [ValType::I32] && ty.results() == [ValType::I32] =>
            {
                found = true
            }
            ("memory", ExternType::Memory(_)) => {}
            ("__heap_base" | "__data_end", ExternType::Global(ty))
                if ty.mutability() == Mutability::Const && ty.content() == ValType::I32 => {}
            _ => return Err(Error::Interface),
        }
    }
    if !found {
        return Err(Error::Interface);
    }
    Ok(())
}

/// A private interpreter store and its only callable entry point.
pub struct Guest {
    kind: Kind,
    store: Store<StoreLimits>,
    entry: Option<TypedFunc<i32, i32>>,
}

impl Guest {
    /// Validate and instantiate a host-reviewed module without ambient imports.
    pub fn new(kind: Kind, module: &[u8]) -> Result<Self, Error> {
        preflight(module)?;
        let mut config = Config::default();
        config
            .allow_start_fn(false)
            .consume_fuel(true)
            .compilation_mode(CompilationMode::Eager)
            .enforced_limits(EnforcedLimits::strict())
            .ignore_custom_sections(true)
            .set_max_recursion_depth(64)
            .wasm_multi_memory(false)
            .wasm_tail_call(false)
            .wasm_reference_types(false)
            .wasm_extended_const(false);
        let engine = Engine::new(&config);
        let module = Module::new(&engine, module).map_err(|_| Error::InvalidModule)?;
        check_exports(&module)?;

        let limits = StoreLimitsBuilder::new()
            .instances(1)
            .memories(1)
            .memory_size(MEMORY_PAGES * 65_536)
            .tables(1)
            .table_elements(TABLE_ELEMENTS)
            .trap_on_grow_failure(true)
            .build();
        let mut store = Store::new(&engine, limits);
        store.limiter(|limits| limits);
        store.set_fuel(CALL_FUEL).map_err(|_| Error::Fuel)?;
        let instance = Instance::new(&mut store, &module, &[]).map_err(|_| Error::InvalidModule)?;
        let entry = instance
            .get_typed_func(&store, ENTRY)
            .map_err(|_| Error::Interface)?;
        Ok(Self {
            kind,
            store,
            entry: Some(entry),
        })
    }

    /// Deliver one FPS sample or seven-bit action mask. A trap or forged
    /// binding permanently suspends this instance until the host replaces it.
    pub fn call(&mut self, value: u16) -> Result<u16, Error> {
        self.call_metered(value).map(|(reply, _)| reply)
    }

    /// Return the validated binding and Wasmi fuel spent on this call alone.
    /// Failed execution or metering leaves the instance suspended.
    pub fn call_metered(&mut self, value: u16) -> Result<(u16, u64), Error> {
        let tag = match self.kind {
            Kind::Fps => 1,
            Kind::Actions if value <= 0x7f => 2,
            Kind::Actions => return Err(Error::InvalidActions),
        };
        let entry = self.entry.take().ok_or(Error::Suspended)?;
        self.store.set_fuel(CALL_FUEL).map_err(|_| Error::Fuel)?;
        let result = entry
            .call(&mut self.store, i32::from(value))
            .map_err(|err| match err.as_trap_code() {
                Some(TrapCode::OutOfFuel) => Error::Fuel,
                _ => Error::Trap,
            })?;
        // Compare the entire word so a guest cannot set reserved bits.
        if result != ((tag << 16) | i32::from(value)) {
            return Err(Error::InvalidReply);
        }
        let remaining = self.store.get_fuel().map_err(|_| Error::Fuel)?;
        let consumed = CALL_FUEL.checked_sub(remaining).ok_or(Error::Fuel)?;
        self.entry = Some(entry);
        Ok((value, consumed))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    // Handwritten core Wasm, one (i32) -> i32 function. Each small section
    // and function body fits a single unsigned LEB128 length byte.
    const HEADER: &[u8] = b"\0asm\x01\0\0\0\x01\x06\x01\x60\x01\x7f\x01\x7f";
    const EXPORT: &[u8] = b"\x07\x0e\x01\x0akestrel_v1\0\0";
    const FPS: &[u8] = &[0x20, 0, 0x41, 0x80, 0x80, 4, 0x72]; // local.get 0 | 1<<16
    const ACTIONS: &[u8] = &[0x20, 0, 0x41, 0x80, 0x80, 8, 0x72];

    fn module(sections: &[u8], body: &[u8]) -> Vec<u8> {
        let mut bytes = HEADER.to_vec();
        bytes.extend([3, 2, 1, 0]);
        bytes.extend(sections);
        bytes.extend(EXPORT);
        let len = u8::try_from(body.len()).unwrap();
        assert!(len < 124);
        bytes.extend([10, len + 4, 1, len + 2, 0]);
        bytes.extend(body);
        bytes.push(0x0b);
        bytes
    }

    #[test]
    fn accepts_exact_bindings_and_resets_fuel() {
        let mut fps = Guest::new(Kind::Fps, &module(&[], FPS)).unwrap();
        for value in [0, 1, 1000, u16::MAX] {
            fps.store.set_fuel(0).unwrap();
            assert_eq!(fps.call(value), Ok(value));
            assert!(fps.store.get_fuel().unwrap() < CALL_FUEL);
        }
        let mut keys = Guest::new(Kind::Actions, &module(&[], ACTIONS)).unwrap();
        assert_eq!(keys.call(128), Err(Error::InvalidActions));
        for mask in 0..=127 {
            assert_eq!(keys.call(mask), Ok(mask));
        }
    }

    #[test]
    fn reports_only_the_current_calls_fuel_for_each_binding() {
        for (kind, body) in [(Kind::Fps, FPS), (Kind::Actions, ACTIONS)] {
            let mut guest = Guest::new(kind, &module(&[], body)).unwrap();
            assert_eq!(guest.call(42), Ok(42));
            for value in [1, 127, 0] {
                let (reply, consumed) = guest.call_metered(value).unwrap();
                assert_eq!(reply, value);
                assert!(consumed > 0);
                assert_eq!(consumed, CALL_FUEL - guest.store.get_fuel().unwrap());
            }
        }
    }

    #[test]
    fn rejects_wrong_kind_changed_value_and_reserved_bits() {
        for body in [
            ACTIONS,
            &[0x41, 0x80, 0x80, 4], // constant 1<<16, missing input
            &[0x20, 0, 0x41, 0x80, 0x80, 0x84, 8, 0x72], // also sets bit 24
        ] {
            let mut guest = Guest::new(Kind::Fps, &module(&[], body)).unwrap();
            assert_eq!(guest.call_metered(1), Err(Error::InvalidReply));
            assert_eq!(guest.call(1), Err(Error::Suspended));
            assert_eq!(guest.call_metered(1), Err(Error::Suspended));
        }
    }

    #[test]
    fn traps_and_loops_suspend_only_the_faulting_instance() {
        for (body, error) in [
            (&[0x00][..], Error::Trap),                        // unreachable
            (&[0x20, 0, 0x10, 0], Error::Trap),                // recursive call
            (&[0x03, 0x40, 0x0c, 0, 0x0b, 0x00], Error::Fuel), // unconditional loop
        ] {
            let mut guest = Guest::new(Kind::Fps, &module(&[], body)).unwrap();
            assert_eq!(guest.call_metered(0), Err(error));
            assert_eq!(guest.call(0), Err(Error::Suspended));
            assert_eq!(guest.call_metered(0), Err(Error::Suspended));
        }
        let mut fresh = Guest::new(Kind::Fps, &module(&[], FPS)).unwrap();
        assert_eq!(fresh.call(1), Ok(1));
    }

    #[test]
    fn denies_oversized_and_malformed_modules_before_use() {
        let valid = module(&[], FPS);
        for end in 0..valid.len() {
            assert!(Guest::new(Kind::Fps, &valid[..end]).is_err());
        }
        assert_eq!(
            Guest::new(Kind::Fps, &vec![0; MODULE_BYTES + 1]).err(),
            Some(Error::Limit)
        );
        for sections in [
            &[5, 3, 1, 0, 65][..],        // initial memory
            &[5, 4, 1, 1, 1, 65],         // explicit memory maximum
            &[4, 5, 1, 0x70, 0, 0x81, 2], // table with 257 entries
        ] {
            assert_eq!(
                Guest::new(Kind::Fps, &module(sections, FPS)).err(),
                Some(Error::Limit)
            );
        }
    }

    #[test]
    fn caps_memory_growth_even_without_a_declared_maximum() {
        let memory = [5, 3, 1, 0, 64];
        let mut body = vec![0x41, 1, 0x40, 0, 0x1a]; // memory.grow 1, drop
        body.extend(FPS);
        let mut guest = Guest::new(Kind::Fps, &module(&memory, &body)).unwrap();
        assert_eq!(guest.call(2), Err(Error::Trap));
        assert_eq!(guest.call(2), Err(Error::Suspended));
    }

    #[test]
    fn refuses_imports_start_and_unapproved_exports() {
        let mut imported = HEADER.to_vec();
        imported.extend([2, 7, 1, 1, b'x', 1, b'y', 0, 0]);
        imported.extend(EXPORT);
        let mut started = module(&[], FPS);
        let after_exports = HEADER.len() + 4 + EXPORT.len();
        started.splice(after_exports..after_exports, [8, 1, 0]);
        let mut renamed = module(&[], FPS);
        renamed[HEADER.len() + 8] = b'X';
        let mut wrong_type = module(&[], &[0x42, 0]);
        wrong_type[HEADER.len() - 1] = 0x7e; // i64 result
        for bytes in [imported, started, renamed, wrong_type] {
            assert_eq!(Guest::new(Kind::Fps, &bytes).err(), Some(Error::Interface));
        }
    }
}
