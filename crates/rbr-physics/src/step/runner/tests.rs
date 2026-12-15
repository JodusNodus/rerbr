use super::stand_in::{code_stand_in, CODE_STAND_INS};
use super::*;
use crate::mem::Backend;
use std::panic::{self, AssertUnwindSafe};
use std::sync::{Arc, Mutex};

#[test]
fn allocator_views_keep_the_boot_runtime_without_mapping_code() {
    use crate::ngp::layout::runtime::Runtime;
    let mut mem = Mem::with_pages(crate::mem::Pages::default());
    mem.set_ngp_runtime(Runtime::new([0x1000, 0x2000, 0x3000], 10));
    let runtime = mem.ngp_runtime().unwrap().clone();
    let mut runner = Runner::new(mem, false);
    assert!(Arc::ptr_eq(runner.image().ngp_runtime().unwrap(), &runtime));
    runner.untrack_allocator();
    assert!(Arc::ptr_eq(runner.image().ngp_runtime().unwrap(), &runtime));
    assert!(runner.image().try_read(0x50d9c4, 1).is_none());
    assert!(runner.image().try_read(0x4f13a7, 4).is_none());
}

#[test]
fn code_stand_ins_match_the_exe() {
    let Some(data) = rbr_formats::data::Data::from_env().filter(|d| d.patch().is_some()) else {
        eprintln!("skipping: RBR_DATA or RBR_PATCH not set");
        return;
    };
    let path = data.resolve("RichardBurnsRally_SSE.exe").expect("the exe");
    let exe = rbr_formats::pe::parse(&std::fs::read(path).unwrap()).unwrap();
    for (at, stand_in) in CODE_STAND_INS {
        let code = exe.read(at, 19).expect("code in the exe");
        assert_eq!(code_stand_in(code), Some(stand_in), "{at:#x}");
    }
}

/// Memory shared by its clones, as an image's is.
#[derive(Default)]
struct Shared(Mutex<BTreeMap<u32, u8>>);

impl Backend for Shared {
    fn read(&self, at: u32, out: &mut [u8]) -> bool {
        let bytes = self.0.lock().unwrap();
        for (i, b) in out.iter_mut().enumerate() {
            match bytes.get(&(at + i as u32)) {
                Some(&v) => *b = v,
                None => return false,
            }
        }
        true
    }

    fn write(&self, at: u32, src: &[u8]) {
        let mut bytes = self.0.lock().unwrap();
        for (i, &b) in src.iter().enumerate() {
            bytes.insert(at + i as u32, b);
        }
    }
}

const UNBOUND: u32 = 0x402000;
const RET_4: u32 = 0x403000;

/// A stack at 0x10000-0x12000, the import slot, and code: a function with no binding and one that is `ret 4`.
fn host(keep_going: bool) -> Runner {
    let mut mem = Mem::with_backend(Arc::new(Shared::default()));
    mem.map(0x10000, &[0; 0x2000]);
    mem.map(QUERY_PERFORMANCE_COUNTER, &[0; 4]);
    for at in [UNBOUND, CRT_SIN] {
        mem.map(at, &[0x90; 64]);
    }
    let code = |bytes: &[u8]| [bytes, &[0xcc; 64][bytes.len()..]].concat();
    mem.map(RET_4, &code(&[0xc2, 0x04, 0x00]));
    Runner::new(mem, keep_going)
}

/// Calls `addr` from a frame of `StepForward` with its entry at 0x11ff0.
fn call(runner: &Runner, addr: u32, ecx: u32, args: &[u32]) -> Called {
    let regs = Regs { eax: 0x77, esp: 0x11ff0, ..Regs::default() };
    runner.with_frame(STEP_FORWARD, &regs, || runner.call(addr, ecx, args))
}

fn stop_of(runner: &Runner, addr: u32, ecx: u32) -> Stop {
    let e = panic::catch_unwind(AssertUnwindSafe(|| call(runner, addr, ecx, &[1]))).unwrap_err();
    e.downcast_ref::<Stopped>().expect("a stop").0.clone()
}

#[test]
fn a_call_with_no_binding_stops_with_its_address_and_caller() {
    let runner = host(false);
    let unbound = Stop::Unbound { addr: UNBOUND, caller: STEP_FORWARD };
    assert_eq!(stop_of(&runner, UNBOUND, 0), unbound);
}

#[test]
fn a_stop_leaves_its_chain_until_it_is_taken() {
    let runner = host(false);
    for _ in 0..2 {
        stop_of(&runner, UNBOUND, 0);
        assert_eq!(runner.take_chain(), vec![STEP_FORWARD]);
    }
    assert!(runner.chain().is_empty());
}

#[test]
fn keep_going_counts_the_stop_and_answers_zero() {
    let runner = host(true);
    assert_eq!(call(&runner, UNBOUND, 0, &[]).eax, 0);
    assert_eq!(call(&runner, UNBOUND, 0, &[]).eax, 0);
    let unbound = Stop::Unbound { addr: UNBOUND, caller: STEP_FORWARD };
    assert_eq!(runner.stops.take(), BTreeMap::from([(unbound, 2)]));
}

#[test]
fn a_call_runs_below_its_caller_with_the_return_slot_and_arguments() {
    let runner = host(false);
    let mem = runner.image_mut();
    // `ret 4` keeps the caller's eax.
    assert_eq!(call(&runner, RET_4, 0, &[0x1234]).eax, 0x77);
    let sp = (0x11ff0 - 0x1000) & !0xf;
    assert_eq!((mem.u32(sp), mem.u32(sp + 4)), (CALL_RET, 0x1234));
}

#[test]
fn the_crt_sine_is_the_x87_model_and_keeps_eax() {
    let runner = host(false);
    let angle = 0.7f32;
    let r = call(&runner, CRT_SIN, 0, &[angle.to_bits()]);
    assert_eq!((r.eax, r.st0.to_bits()), (0x77, trig::x87_sin(angle).to_bits()));
}

#[test]
fn the_pure_crt_allocator_aligns_reuses_by_size_and_zeroes_new_blocks() {
    let mut mem = Mem::new();
    mem.map(0x10000, &[0; 0x2000]);
    for at in [CRT_NEW, CRT_NEW_ARRAY, CRT_DELETE, CRT_DELETE_ARRAY] {
        mem.map(at, &[0x90; 64]);
    }
    let runner = Runner::new(mem, false);
    let a = call(&runner, CRT_NEW_ARRAY, 0, &[0x21]).eax;
    let b = call(&runner, CRT_NEW, 0, &[0x30]).eax;
    assert_eq!(a % 16, 0);
    assert_eq!(b % 16, 0);
    assert_ne!(a, b);
    runner.image_mut().map(a, &[0xaa; 0x21]);
    call(&runner, CRT_DELETE_ARRAY, 0, &[a]);
    call(&runner, CRT_DELETE, 0, &[b]);
    assert_eq!(call(&runner, CRT_NEW, 0, &[0x30]).eax, b);
    assert_eq!(call(&runner, CRT_NEW_ARRAY, 0, &[0x21]).eax, a);
    assert_eq!(runner.image().read(a, 0x21), vec![0; 0x21]);

    {
        let _run = RunGuard::new(&runner.run_depth);
        assert_eq!(runner.image().read(a, 4), [0, 0, 0, 0]);
    }
    assert_eq!(runner.allocator_unwritten_reads(), (a..a + 4).collect::<Vec<_>>());
}

#[test]
fn direct_allocations_share_the_crt_heap_count_runs_and_leave_the_stack_alone() {
    let runner = host(false);
    let block = call(&runner, CRT_NEW, 0, &[0x21]).eax;
    runner.image_mut().map(block, &[0xaa; 0x21]);
    let entered = runner.entered();
    let stack = runner.image().read(0x10000, 0x2000);
    let frame = crate::step::car_body::Frame::new(&runner, 0x11ff0);

    frame.free(block);
    assert_eq!(runner.entered(), entered + 1);
    assert_eq!(frame.alloc(0x21), block);
    assert_eq!(runner.entered(), entered + 2);
    assert_eq!(runner.image().read(block, 0x21), vec![0; 0x21]);
    runner.free(block);
    assert_eq!(runner.entered(), entered + 3);
    assert_eq!(runner.image().read(0x10000, 0x2000), stack);

    assert_eq!(call(&runner, CRT_NEW_ARRAY, 0, &[0x21]).eax, block);
    call(&runner, CRT_DELETE_ARRAY, 0, &[block]);
    assert_eq!(runner.alloc(0x21), block);
    assert_eq!(runner.entered(), entered + 6);
}
