//! Synthetic console programs lowered on any host (no GPU), their DXIL
//! calls inspected ([`super::shader::LAST_CALLS`]):
//!
//! - scalar buffer loads through a raw view read up to four dwords per
//!   `rawBufferLoad`, as the console does, not one per dword (`lower.rs`
//!   `raw_dwords`);
//! - a pixel program's `v_readfirstlane_b32` gives a helper lane its own
//!   value only inside a loop (`lower.rs` `helper_reads_own`, `in_loop`);
//! - both only on a host with waves of 64 (`lower.rs` `host_waves_of_64`).

use super::bitcode::CallArg;
use super::lower;
use super::shader::LAST_CALLS;
use crate::native::{
    ComputeIo, HwStage, NativeProgram, ResourceType, RootParam, RootType, StageIo, UsedResource,
};
use crate::{gfx10, io, ir, resource, structure};

const S_ENDPGM: u32 = 0xBF81_0000;

/// SOP1 `s_mov_b32 sdst, src0`.
const fn s_mov_b32(sdst: u8, src0: u8) -> u32 {
    0xBE80_0000 | (sdst as u32) << 16 | 0x03 << 8 | src0 as u32
}

/// SOP2 `s_sub_u32 sdst, src0, src1`.
const fn s_sub_u32(sdst: u8, src0: u8, src1: u8) -> u32 {
    0x8000_0000 | 0x01 << 23 | (sdst as u32) << 16 | (src1 as u32) << 8 | src0 as u32
}

/// SOPC `s_cmp_lg_u32 src0, src1`.
const fn s_cmp_lg_u32(src0: u8, src1: u8) -> u32 {
    0xBF00_0000 | 0x07 << 16 | (src1 as u32) << 8 | src0 as u32
}

/// SOPP `s_cbranch_scc1` by `dwords` from the next instruction.
const fn s_cbranch_scc1(dwords: i16) -> u32 {
    0xBF85_0000 | dwords as u16 as u32
}

/// SMEM `op s[dst..], s[base:base+1], offset` (soffset = null).
const fn smem(op: u32, dst: u8, base: u8, offset: u32) -> [u32; 2] {
    [
        0x3D << 26 | op << 18 | (dst as u32) << 6 | (base as u32 >> 1),
        125 << 25 | offset,
    ]
}

/// VOP1 `op vdst, src0` (`src0`: 0..105 SGPR, 128.. inline, 256.. VGPR).
const fn vop1(op: u16, vdst: u8, src0: u16) -> u32 {
    0x7E00_0000 | (vdst as u32) << 17 | (op as u32) << 9 | (src0 as u32 & 0x1FF)
}

/// VOP2 `op vdst, src0, vsrc1`.
const fn vop2(op: u32, vdst: u8, src0: u16, vsrc1: u8) -> u32 {
    op << 25 | (vdst as u32) << 17 | (vsrc1 as u32) << 9 | (src0 as u32 & 0x1FF)
}

/// VOP3 `v_mbcnt_lo_u32_b32 vdst, -1, 0`: the lane's index (a value that
/// differs between lanes).
const fn v_mbcnt_lo(vdst: u8) -> [u32; 2] {
    [0xD400_0000 | 0x365 << 16 | vdst as u32, 0xC1 | 0x80 << 9]
}

/// MUBUF `buffer_store_dword vdata, off, s[srsrc:srsrc+3], 0`.
const fn buffer_store_dword(vdata: u8, srsrc: u8) -> [u32; 2] {
    [
        0x38 << 26 | 0x1C << 18,
        0x80 << 24 | ((srsrc as u32 >> 2) & 0x1F) << 16 | (vdata as u32) << 8,
    ]
}

/// MUBUF `buffer_load_dword vdata, vaddr, s[srsrc:srsrc+3], 0 offen
/// offset:offset`.
const fn buffer_load_dword_offen(vdata: u8, vaddr: u8, srsrc: u8, offset: u32) -> [u32; 2] {
    [
        0x38 << 26 | 0x0C << 18 | 1 << 12 | offset,
        0x80 << 24 | ((srsrc as u32 >> 2) & 0x1F) << 16 | (vdata as u32) << 8 | vaddr as u32,
    ]
}

const V_MOV: u16 = 0x001;
const V_READFIRSTLANE: u16 = 0x002;
const V_ADD_NC_U32: u32 = 0x25;

/// A console program of `stage` with 4 root constants in `s0..s3` and a
/// table (user data `s4`) holding a raw UAV (dword 0, loaded to `s[8:11]`)
/// and a raw SRV (dword 8, loaded to `s[12:15]`): runs `body`, then stores
/// `v0` through the UAV. Lowered; returns its calls.
fn lower_program(stage: HwStage, body: &[u32]) -> Vec<(String, Vec<CallArg>)> {
    lower_program_with(stage, body, ResourceType::Srv)
}

/// [`lower_program`] with the table's second view (`s[12:15]`) of `kind`.
fn lower_program_with(
    stage: HwStage,
    body: &[u32],
    kind: ResourceType,
) -> Vec<(String, Vec<CallArg>)> {
    let mut words = vec![s_mov_b32(5, 0x80)];
    words.extend(smem(0x02, 8, 4, 0)); // s_load_dwordx4 s[8:11], s[4:5], 0
    words.extend(smem(0x02, 12, 4, 32)); // s_load_dwordx4 s[12:15], s[4:5], 32
    words.extend_from_slice(body);
    words.extend(buffer_store_dword(0, 8));
    words.push(S_ENDPGM);
    let code: Vec<u8> = words.iter().flat_map(|w| w.to_le_bytes()).collect();
    // The encodings above are the instructions they are named for.
    let names: Vec<String> = gfx10::decode(&code)
        .expect("decode")
        .iter()
        .filter_map(|i| i.name().map(str::to_owned))
        .collect();
    assert_eq!(
        names.last().map(String::as_str),
        Some("s_endpgm"),
        "{names:?}"
    );
    let table = |kind, dword| UsedResource {
        kind,
        root: RootType::Table,
        table_offset_dwords: dword,
        lower_bound: 0,
        stride: 0,
        dwords: 4,
        user_data: 4,
        slot: 1,
    };
    let native = NativeProgram {
        stage,
        wave64: stage == HwStage::Ps,
        vgprs: 8,
        layout: vec![
            RootParam {
                root: RootType::Constants,
                table_offset_dwords: 0,
                sgprs: 4,
                base_register: 0,
                user_data: 0,
                slot: 0,
            },
            RootParam {
                root: RootType::Table,
                table_offset_dwords: 0,
                sgprs: 1,
                base_register: 0,
                user_data: 4,
                slot: 1,
            },
        ],
        used: vec![table(ResourceType::Uav, 0), table(kind, 8)],
        io: match stage {
            HwStage::Ps => StageIo::Ps {
                inputs: Vec::new(),
                input_addr: 0,
                db_shader_control: 0,
                patches: Vec::new(),
            },
            _ => StageIo::Cs(ComputeIo {
                rsrc2: 5 << 1, // 5 user SGPRs: s0..s4
                threads: [64, 1, 1],
            }),
        },
        code,
    };
    let p = ir::build(&native.code, native.wave64, native.vgprs).expect("ir::build");
    let st = structure::structure(&p).expect("structure");
    let res =
        resource::track(&p, &native.layout, native.stage, Some(&st)).expect("resource::track");
    let io = io::raise(&p, &native).expect("io::raise");
    lower::lower(&lower::Parts {
        native: &native,
        p: &p,
        st: &st,
        io: &io,
        res: &res,
        inputs: Vec::new(),
        outputs: Vec::new(),
        prims: Vec::new(),
        mesh_stride: 0,
    })
    .expect("lower");
    LAST_CALLS.with(|c| c.borrow().clone())
}

/// The masks of the `rawBufferLoad`s through a view picked from the heap
/// (a table's SRV; the host's own tables are root views), in order.
fn heap_load_masks(calls: &[(String, Vec<CallArg>)]) -> Vec<i64> {
    // A handle: through `annotateHandle` to the call that made it.
    let made = |mut n: usize| loop {
        match (calls[n].0.as_str(), calls[n].1.get(1)) {
            ("dx.op.annotateHandle", Some(&CallArg::Call(m))) => n = m,
            _ => return calls[n].0.as_str(),
        }
    };
    calls
        .iter()
        .filter(|(name, _)| name.starts_with("dx.op.rawBufferLoad"))
        .filter(|(_, args)| {
            matches!(args[1], CallArg::Call(h) if made(h) == "dx.op.createHandleFromHeap")
        })
        .map(|(_, args)| match args[4] {
            CallArg::Int(mask) => mask,
            a => panic!("a mask that is no constant: {a:?}"),
        })
        .collect()
}

#[test]
fn scalar_buffer_loads_read_four_dwords_at_a_time() {
    // s_buffer_load_dword, _x2, _x4, _x8, _x16 s[16..], s[12:15], 0; then
    // every dword summed into v0 (so each is read).
    for (op, count, masks) in [
        (0x08, 1u8, vec![0x1]),
        (0x09, 2, vec![0x3]),
        (0x0A, 4, vec![0xF]),
        (0x0B, 8, vec![0xF, 0xF]),
        (0x0C, 16, vec![0xF, 0xF, 0xF, 0xF]),
    ] {
        let mut body = smem(op, 16, 12, 0).to_vec();
        body.push(vop1(V_MOV, 0, 16));
        for k in 1..count {
            body.push(vop2(V_ADD_NC_U32, 0, u16::from(16 + k), 0));
        }
        let calls = lower_program(HwStage::Cs, &body);
        assert_eq!(heap_load_masks(&calls), masks, "{count} dwords");
    }
}

#[test]
fn a_partial_last_group_loads_only_its_dwords() {
    // Two loads of three dwords' worth: x2 at 0 and x1 at 8, then x4 at 16
    // read as 2 + 1 + 4 dwords, each load its own group.
    let mut body = smem(0x09, 16, 12, 0).to_vec();
    body.extend(smem(0x08, 18, 12, 8));
    body.extend(smem(0x0A, 20, 12, 16));
    body.push(vop1(V_MOV, 0, 16));
    for s in 17..24u16 {
        body.push(vop2(V_ADD_NC_U32, 0, s, 0));
    }
    let calls = lower_program(HwStage::Cs, &body);
    assert_eq!(heap_load_masks(&calls), vec![0x3, 0x1, 0xF]);
}

/// How many `isHelperLane` calls a program makes.
fn helper_asks(calls: &[(String, Vec<CallArg>)]) -> usize {
    calls
        .iter()
        .filter(|(name, _)| name.starts_with("dx.op.isHelperLane"))
        .count()
}

/// `v1` = the lane's index, then `v_readfirstlane_b32 s20, v1` (inside a
/// three-pass loop if `looped`), `v0 = s20`.
fn first_lane_body(looped: bool) -> Vec<u32> {
    let mut body = v_mbcnt_lo(1).to_vec();
    if looped {
        body.push(s_mov_b32(21, 0x83)); // s21 = 3
        // loop: readfirstlane; s21 -= 1; s21 != 0 ? loop
        body.push(vop1(V_READFIRSTLANE, 20, 257));
        body.push(s_sub_u32(21, 21, 0x81));
        body.push(s_cmp_lg_u32(21, 0x80));
        body.push(s_cbranch_scc1(-4));
    } else {
        body.push(vop1(V_READFIRSTLANE, 20, 257));
    }
    body.push(vop1(V_MOV, 0, 20));
    body
}

#[test]
fn helper_lanes_take_their_own_value_only_inside_a_loop() {
    assert_eq!(
        helper_asks(&lower_program(HwStage::Ps, &first_lane_body(false))),
        0,
        "outside a loop"
    );
    assert!(
        helper_asks(&lower_program(HwStage::Ps, &first_lane_body(true))) > 0,
        "inside a loop"
    );
    // Not a pixel program: never.
    assert_eq!(
        helper_asks(&lower_program(HwStage::Cs, &first_lane_body(true))),
        0,
        "compute"
    );
}

#[test]
fn on_waves_of_32_the_translation_is_the_one_before() {
    // (`lower.rs` `host_waves_of_64`: measured on waves of 64 only.)
    let prev = super::lower::TEST_HOST_WAVE32.replace(Some(true));
    let mut body = smem(0x0A, 16, 12, 0).to_vec();
    body.push(vop1(V_MOV, 0, 16));
    for k in 17..20u16 {
        body.push(vop2(V_ADD_NC_U32, 0, k, 0));
    }
    let masks = heap_load_masks(&lower_program(HwStage::Cs, &body));
    let outside = helper_asks(&lower_program(HwStage::Ps, &first_lane_body(false)));
    super::lower::TEST_HOST_WAVE32.set(prev);
    assert_eq!(masks, vec![0x1; 4], "one load per dword");
    assert!(outside > 0, "a helper lane takes its own value outside a loop too");
}

/// What bounds the byte offset of each `rawBufferLoad` of four dwords
/// (a table's constant view reads its rows that way,
/// `lower.rs` `constants_row`): `Some(bound)` where a `UMin` bounds the
/// offset itself, `None` where the offset is a sum (the bound moved onto
/// the base, `shader.rs` `Shader::bound`). Also every `UMin` bound.
fn row_bounds(calls: &[(String, Vec<CallArg>)]) -> (Vec<Option<i64>>, Vec<i64>) {
    let umin = |args: &[CallArg]| match args {
        [CallArg::Int(40), _, CallArg::Int(b)] => Some(*b),
        _ => None,
    };
    let rows = calls
        .iter()
        .filter(|(n, a)| n.starts_with("dx.op.rawBufferLoad") && a.get(4) == Some(&CallArg::Int(15)))
        .map(|(_, a)| match a[2] {
            CallArg::Call(i) => Some(umin(&calls[i].1).expect("a UMin")),
            _ => None,
        })
        .collect();
    let all = calls
        .iter()
        .filter(|(n, _)| n.starts_with("dx.op.binary.i32"))
        .filter_map(|(_, a)| umin(a))
        .collect();
    (rows, all)
}

#[test]
fn a_constant_row_bounds_its_base_up_to_the_last_row_that_stays_in_bounds() {
    use super::shader::CONSTANTS_REACH;
    const MOST: i64 = 0x7fff_ffc0;
    // `s_buffer_load_dword s16, s[12:15], offset` through a table's
    // constant view (its bytes at `at`, bounded at `CONSTANTS_REACH` in
    // units of 16 bytes before the shift that makes it a byte, so the
    // offset shows its alignment): its row `at + offset` takes no bound
    // while `offset` is at most `MOST - CONSTANTS_REACH` (0xffc0), as the
    // sum stays within `MOST`; one row further, and at the largest offset
    // an SMEM instruction holds, the sum is bounded itself.
    let units = CONSTANTS_REACH as i64 >> 4;
    for (offset, want) in [
        (0x0, None),
        (0x10, None),
        (0xffc0, None),
        (0xffd0, Some(MOST)),
        (0xf_fff0, Some(MOST)),
    ] {
        let mut body = smem(0x08, 16, 12, offset).to_vec();
        body.push(vop1(V_MOV, 0, 16));
        let calls = lower_program_with(HwStage::Cs, &body, ResourceType::Cbv);
        let (rows, all) = row_bounds(&calls);
        assert_eq!(rows, vec![want], "offset {offset:#x}");
        assert!(all.contains(&units), "offset {offset:#x}: no bound on the units in {all:#x?}");
        assert!(
            !all.contains(&(CONSTANTS_REACH as i64)),
            "offset {offset:#x}: a second bound on the byte in {all:#x?}"
        );
    }
}

/// Two loads 16 bytes apart from one per-lane byte through a table's raw
/// view (a view the host begins early, `lower.rs` `shifted`). On waves of
/// 64 the base is bounded and shifted once: in a pixel program
/// `min(base, RAW_MOST - 64 - shift) + shift` and both loads read at sums;
/// in a compute program the shifted base is bounded at `RAW_MOST - 64`, the
/// first load reads there and the second 16 on. No load keeps a bound of
/// its own. On waves of 32 each load's offset is bounded itself.
#[test]
fn loads_from_one_base_share_its_bound() {
    use super::shader::RAW_MOST;
    let mut body = v_mbcnt_lo(1).to_vec();
    body.extend(buffer_load_dword_offen(2, 1, 12, 0));
    body.extend(buffer_load_dword_offen(3, 1, 12, 16));
    body.push(vop2(V_ADD_NC_U32, 0, 256 + 2, 3));
    // Each one-dword load's offset: `Some(bound)` where a `UMin` gives it,
    // `None` where it is a sum.
    let offsets = |stage: HwStage, wave32: bool| {
        let prev = super::lower::TEST_HOST_WAVE32.replace(Some(wave32));
        let calls = lower_program(stage, &body);
        super::lower::TEST_HOST_WAVE32.set(prev);
        // A handle: through `annotateHandle` to the call that made it.
        let made = |mut n: usize| loop {
            match (calls[n].0.as_str(), calls[n].1.get(1)) {
                ("dx.op.annotateHandle", Some(&CallArg::Call(m))) => n = m,
                _ => return &calls[n],
            }
        };
        // (Not the table's list words, `t<SLOT_TABLES>`: one base per
        // table, `Lower::list_base`.)
        let list = |a: &[CallArg]| {
            matches!(a[1], CallArg::Call(h) if made(h).1.get(2)
                == Some(&CallArg::Int(super::shader::SLOT_TABLES.into())))
        };
        calls
            .iter()
            .filter(|(n, a)| {
                n.starts_with("dx.op.rawBufferLoad") && a.get(4) == Some(&CallArg::Int(1)) && !list(a)
            })
            .map(|(_, a)| match a[2] {
                CallArg::Call(i) => match calls[i].1[..] {
                    [CallArg::Int(40), _, CallArg::Int(b)] => Some(b),
                    _ => panic!("an offset from {}", calls[i].0),
                },
                _ => None,
            })
            .collect::<Vec<_>>()
    };
    let (most, cap) = (RAW_MOST as i64, RAW_MOST as i64 - 64);
    // (The host's shift words are one-dword loads too, bounded at `most`.)
    let o = offsets(HwStage::Ps, false);
    assert_eq!(o.iter().filter(|b| b.is_none()).count(), 2, "{o:?}");
    assert!(o.iter().all(|&b| b.is_none() || b == Some(most)), "{o:?}");
    let o = offsets(HwStage::Cs, false);
    assert!(o.windows(2).any(|w| w == [Some(cap), None]), "{o:?}");
    assert_eq!(o.iter().filter(|b| b.is_none()).count(), 1, "{o:?}");
    for stage in [HwStage::Ps, HwStage::Cs] {
        let o = offsets(stage, true);
        assert!(o.iter().all(|&b| b == Some(most)), "{o:?}");
    }
}

/// `lower.rs` `legacy_mul`'s `fmulz` form (`fmulz_form`, larpcity/larp#5565), modelled on the
/// CPU: `(b == 0 ? 0 : a) × (a == 0 ? 0 : b)`, and `a × (a == 0 ? 0 : k)` for a constant
/// non-zero `k`, give the console's legacy product (`0` where a factor is `±0`, else `a × b`)
/// for every pair of edge values, but for the sign of a zero. A constant `0` keeps the
/// two-select form: `a × 0` would be NaN for an infinite or NaN `a`.
#[test]
fn the_fmulz_form_is_the_legacy_product_but_for_the_sign_of_a_zero() {
    let edges = [
        0.0f32, -0.0, 1.0, -1.0, 0.5, -2.0, 3.0e38, -3.0e38, 1.0e-38, f32::MIN_POSITIVE,
        f32::INFINITY, f32::NEG_INFINITY, f32::NAN,
    ];
    let legacy = |a: f32, b: f32| if a == 0.0 || b == 0.0 { 0.0 } else { a * b };
    let two = |a: f32, b: f32| (if b == 0.0 { 0.0 } else { a }) * (if a == 0.0 { 0.0 } else { b });
    let one = |a: f32, k: f32| a * (if a == 0.0 { 0.0 } else { k });
    let same = |got: f32, want: f32| {
        (got.is_nan() && want.is_nan()) || got == want // (`==`: +0 and -0 alike)
    };
    for &a in &edges {
        for &b in &edges {
            assert!(same(two(a, b), legacy(a, b)), "({a}, {b}): {} {}", two(a, b), legacy(a, b));
            if b != 0.0 {
                assert!(same(one(a, b), legacy(a, b)), "({a}, k = {b}): {} {}", one(a, b), legacy(a, b));
            }
        }
    }
    // Why a constant 0 is left out of the one-select form.
    assert!(one(f32::INFINITY, 0.0).is_nan() && legacy(f32::INFINITY, 0.0) == 0.0);
}
