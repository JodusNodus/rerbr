use super::heap::RunGuard;
use super::ret_stand_ins::{ret_pops, RET_STAND_INS};
use super::*;
use std::sync::Arc;

#[test]
fn allocator_views_keep_the_boot_runtime_without_mapping_code() {
    use crate::ngp::layout::runtime::Runtime;
    let mut mem = Mem::with_pages(crate::mem::Pages::default());
    mem.set_ngp_runtime(Runtime::new([0x1000, 0x2000, 0x3000], 10));
    let runtime = mem.ngp_runtime().unwrap().clone();
    let mut runner = Runner::new(mem);
    assert!(Arc::ptr_eq(runner.image().ngp_runtime().unwrap(), &runtime));
    runner.untrack_allocator();
    assert!(Arc::ptr_eq(runner.image().ngp_runtime().unwrap(), &runtime));
    assert!(runner.image().try_read(0x50d9c4, 1).is_none());
    assert!(runner.image().try_read(0x4f13a7, 4).is_none());
}

#[test]
fn ret_stand_ins_match_the_exe() {
    let Some(data) = rbr_formats::data::Data::from_env().filter(|d| d.patch().is_some()) else {
        eprintln!("skipping: RBR_DATA or RBR_PATCH not set");
        return;
    };
    let path = data.resolve("RichardBurnsRally_SSE.exe").expect("the exe");
    let exe = rbr_formats::pe::parse(&std::fs::read(path).unwrap()).unwrap();
    for (at, pops) in RET_STAND_INS {
        let code = exe.read(at, 19).expect("code in the exe");
        assert_eq!(ret_pops(code), Some(pops), "{at:#x}");
    }
}

#[test]
fn the_pure_crt_allocator_aligns_reuses_by_size_and_zeroes_new_blocks() {
    let mut mem = Mem::new();
    mem.map(0x10000, &[0; 0x2000]);
    let runner = Runner::new(mem);
    let a = runner.alloc(0x21);
    let b = runner.alloc(0x30);
    assert_eq!(a % 16, 0);
    assert_eq!(b % 16, 0);
    assert_ne!(a, b);
    runner.image_mut().map(a, &[0xaa; 0x21]);
    runner.free(a);
    runner.free(b);
    assert_eq!(runner.alloc(0x30), b);
    assert_eq!(runner.alloc(0x21), a);
    assert_eq!(runner.image().read(a, 0x21), vec![0; 0x21]);

    {
        let _run = RunGuard::new(&runner.run_depth);
        assert_eq!(runner.image().read(a, 4), [0, 0, 0, 0]);
    }
    assert_eq!(runner.allocator_unwritten_reads(), (a..a + 4).collect::<Vec<_>>());
}

#[test]
fn direct_allocations_count_runs_and_leave_the_stack_alone() {
    let mut mem = Mem::new();
    mem.map(0x10000, &[0; 0x2000]);
    let runner = Runner::new(mem);
    let block = runner.alloc(0x21);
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
}

#[test]
fn a_call_the_host_places_is_below_the_running_frame() {
    let runner = Runner::new(Mem::new());
    runner.with_frame(STEP_FORWARD, 0x11ff0, || {
        assert_eq!(runner.call_esp(0), (0x11ff0 - 0x1000) & !0xf);
        assert_eq!(runner.call_esp(0x11000), 0x11000);
        assert_eq!(runner.chain(), vec![STEP_FORWARD]);
    });
    assert!(runner.chain().is_empty());
}
