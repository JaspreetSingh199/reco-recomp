#[inline]
fn dispatch_arm_ddraw_surface_method(frame: &GuestCallFrame, crt: &mut CrtState, io: &mut dyn GuestIo, index: u8) -> Result<ProviderReturn, DispatchError> {
                if std::env::var_os("RECOIL_DDRAW_METHOD_TRACE").is_some() {
                    eprintln!(
                        "DDRAW_SURFACE_METHOD_ENTER index={index} args={:?}",
                        frame.arguments
                    );
                }
                let this = frame.arguments[0];
                let base = ddraw_surface_base_or_self(crt, this);
                match index {
                    0 => dispatch_surface_slot_0(base, frame, crt, io),
                    1 => dispatch_surface_slot_1(this, io),
                    2 => dispatch_surface_slot_2(this, crt, io),
                    3 => dispatch_surface_slot_3(base, frame, crt, io),
                    5 => dispatch_surface_slot_5(base, frame, crt, io),
                    7 => dispatch_surface_slot_7(base, frame, crt, io),
                    11 => dispatch_surface_slot_11(base, frame, crt, io),
                    12 => dispatch_surface_slot_12(this, base, frame, crt, io),
                    14 => dispatch_surface_slot_14(this, base, frame, crt, io),
                    15 => dispatch_surface_slot_15(this, base, frame, crt, io),
                    16 => dispatch_surface_slot_16(base, frame, crt, io),
                    17 => dispatch_surface_slot_17(this, base, frame, crt, io),
                    19 => dispatch_surface_slot_19(this, base, frame, crt, io),
                    20 => dispatch_surface_slot_20(base, frame, crt, io),
                    21 => dispatch_surface_slot_21(index, base, frame, crt, io),
                    22 => dispatch_surface_slot_22(base, frame, crt, io),
                    24 => dispatch_surface_slot_24(base, crt),
                    25 => dispatch_surface_slot_25(base, frame, crt, io),
                    26 => dispatch_surface_slot_26(this, base, frame, crt, io),
                    27 => dispatch_surface_slot_27(base, crt),
                    28 => dispatch_surface_slot_28(base, frame, crt, io),
                    29 => dispatch_surface_slot_29(base, frame, crt, io),
                    30 => dispatch_surface_slot_30(base, frame, crt),
                    31 => dispatch_surface_slot_31(base, frame, crt, io),
                    32 => dispatch_surface_slot_32(base, frame, crt, io),
                    33 | 34 | 35 => dispatch_surface_slot_33_34_35(base, crt),
                    37 | 38 => dispatch_surface_slot_37_38(index, base, frame, crt),
                    _ => dispatch_surface_slot_unsupported(index),
                }
            }
