    use super::*;
    #[test]
    fn extended_render_modes_keep_a_valid_retail_selector() {
        assert_eq!(render_mode_plan(800,600),Some((6,false)));
        assert_eq!(render_mode_plan(1024,768),Some((7,false)));
        for (w,h) in [(1280,720),(1280,800),(1600,900),(1920,1080),(2560,1440),(3840,2160)] {
            assert_eq!(render_mode_plan(w,h),Some((7,true)));
        }
        assert_eq!(render_mode_plan(640,480),None);
        assert_eq!(render_mode_plan(0,0),None);
    }
    #[test]
    fn native_memory_checks_permissions_and_bounds() {
        let mut m=NativeMemory::default();
        m.insert(0x1000,vec![0;8],true).unwrap();
        m.insert(0x2000,vec![0;8],false).unwrap();
        assert!(m.insert(0x1004,vec![0;8],true).is_err());
        m.write_u32(0x1004,42).unwrap();
        assert_eq!(m.read_u32(0x1004).unwrap(),42);
        assert!(m.write_u32(0x1006,99).is_err());
        assert_eq!(m.read_u32(0x1004).unwrap(),42);
        assert!(m.write_u32(0x2000,42).is_err());
        assert!(m.read_u32(0x3000).is_err());
        assert!(m.allocate(4).is_err());
    }
