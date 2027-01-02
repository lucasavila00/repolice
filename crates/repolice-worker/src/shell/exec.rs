//! Runs one WebAssembly program: arguments, a stdin, the files, and sinks for the output.

use std::collections::HashMap;
use std::io::Read as _;
use std::path::Path;
use std::sync::{Arc, Condvar, Mutex};
use std::time::{Duration, Instant};

use flate2::read::GzDecoder;
use tar::Archive;
use wasmtime::{
    Cache, CacheConfig, Config, Engine, InstanceAllocationStrategy, InstancePre, Linker, Module,
    OptLevel, PoolingAllocationConfig, Store, StoreLimitsBuilder, Trap,
};

use super::io::{Io, MOST};
use super::vfs::Vfs;
use super::wasi::{Exit, State, add_to_linker};

/// The most memory of one program.
const MEMORY: usize = 1 << 30;
/// How often the clock of the engine ticks. A program stops only at a tick.
const TICK: Duration = Duration::from_millis(100);

/// The most programs that run at the same time. A task needs one: the parts of a pipe run one after the other. With no free slot, the
/// next program waits.
struct Slots(Mutex<u32>, Condvar);

struct Slot<'a>(&'a Slots);

impl Slots {
    fn take(&self) -> Slot<'_> {
        *self.1.wait_while(self.0.lock().unwrap(), |free| *free == 0).unwrap() -= 1;
        Slot(self)
    }
}

impl Drop for Slot<'_> {
    fn drop(&mut self) {
        *self.0.0.lock().unwrap() += 1;
        self.0.1.notify_one();
    }
}

/// The release of wasi-programs: the real programs, compiled to WebAssembly.
static ARCHIVE: &[u8] = include_bytes!(concat!(env!("OUT_DIR"), "/programs.tar.gz"));

/// The programs, compiled one time for all the tasks.
pub struct Programs {
    engine: Engine,
    slots: Slots,
    modules: HashMap<String, InstancePre<State>>,
}

/// The module that has a program.
pub fn module_of(name: &str) -> Option<&'static str> {
    Some(match name {
        "rg" => "rg",
        "grep" => "grep",
        "sed" => "sed",
        "find" => "find",
        "awk" => "gawk",
        "diff" => "diff",
        "jq" => "jq",
        "git" => "git",
        "head" | "tail" | "cat" | "nl" | "ls" | "sort" | "wc" | "cut" | "tr" | "uniq" | "comm"
        | "paste" | "printf" | "basename" | "dirname" | "seq" | "tac" | "realpath" | "readlink"
        | "fold" | "expand" | "sha256sum" | "od" | "base64" => "coreutils",
        _ => return None,
    })
}

impl Programs {
    /// Loads each program. The first start compiles them, and keeps the result in `cache`. wasmtime puts its own version and the hash
    /// of the program in the name of each file there.
    pub fn load(cache: &Path, at_once: u32) -> wasmtime::Result<Self> {
        let mut config = Config::new();
        config.cranelift_opt_level(OptLevel::Speed);
        config.async_stack_size(16 << 20);
        config.max_wasm_stack(super::STACK / 4);
        config.epoch_interruption(true);
        let mut kept = CacheConfig::new();
        kept.with_directory(cache);
        config.cache(Some(Cache::new(kept)?));
        // Each start gets a slot with the first memory of the program, which the kernel copies when the program writes. The end of the
        // program gives the slot back empty.
        let mut pool = PoolingAllocationConfig::new();
        pool.total_core_instances(at_once).total_memories(at_once).total_tables(at_once);
        pool.total_gc_heaps(at_once).max_memory_size(MEMORY).table_elements(20_000);
        config.allocation_strategy(InstanceAllocationStrategy::Pooling(pool));
        let engine = Engine::new(&config)?;
        let clock = engine.weak();
        std::thread::spawn(move || {
            while let Some(engine) = clock.upgrade() {
                engine.increment_epoch();
                drop(engine);
                std::thread::sleep(TICK);
            }
        });
        let mut linker = Linker::new(&engine);
        add_to_linker(&mut linker)?;
        let mut modules = HashMap::new();
        for file in Archive::new(GzDecoder::new(ARCHIVE)).entries()? {
            let mut file = file?;
            let path = file.path()?.into_owned();
            if path.extension().is_none_or(|extension| extension != "wasm") {
                continue;
            }
            let name = path.file_stem().unwrap_or_default().to_string_lossy().into_owned();
            let mut bytes = vec![];
            file.read_to_end(&mut bytes)?;
            modules.insert(name, linker.instantiate_pre(&Module::new(&engine, bytes)?)?);
        }
        Ok(Self { engine, slots: Slots(Mutex::new(at_once), Condvar::new()), modules })
    }

    pub fn has(&self, module: &str) -> bool {
        self.modules.contains_key(module)
    }

    /// Runs a program to its end, and gives its exit code.
    pub fn run(
        &self,
        module: &str,
        args: &[String],
        env: &[(&str, &str)],
        files: &Arc<Vfs>,
        io: &Io,
        until: Instant,
    ) -> Result<i32, String> {
        // It goes back after the store.
        let _slot = self.slots.take();
        let pre = self.modules.get(module).ok_or_else(|| format!("no module {module}"))?;
        let limits = StoreLimitsBuilder::new().memory_size(MEMORY).build();
        let mut store =
            Store::new(&self.engine, State::new(files.clone(), args, env, io.clone(), limits));
        store.limiter(|state| &mut state.limits);
        let left = until.saturating_duration_since(Instant::now());
        store.set_epoch_deadline((left.as_millis() / TICK.as_millis()) as u64 + 1);
        let ended = pre
            .instantiate(&mut store)
            .and_then(|instance| instance.get_typed_func::<(), ()>(&mut store, "_start"))
            .and_then(|start| start.call(&mut store, ()));
        if store.data().is_full {
            return Err(format!("it wrote more than {} MB", MOST >> 20));
        }
        let Err(error) = ended else { return Ok(0) };
        match (error.downcast_ref::<Exit>(), error.downcast_ref::<Trap>()) {
            (Some(Exit(code)), _) => Ok(*code),
            (_, Some(Trap::Interrupt)) => Err(super::TOO_LONG.to_owned()),
            _ => Err(format!("it crashed: {error}")),
        }
    }
}
