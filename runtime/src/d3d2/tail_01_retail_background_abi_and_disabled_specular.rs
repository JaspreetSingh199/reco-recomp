#[cfg(test)]
#[test]
fn retail_background_abi_and_disabled_specular() {
    assert_eq!(ObjectKind::Viewport.stack_bytes(8),Some(8));
    assert_eq!(ObjectKind::Viewport.stack_bytes(9),Some(12));
    let mut device=DevicePrototype::default();
    assert!(device.set_render_state(29,0).is_ok());
    assert_eq!(device.get_render_state(29).unwrap(),0);
    assert!(device.set_render_state(29,1).is_err());
}

fn flat_shaded(draw: TriangleDraw) -> Result<TriangleDraw,String> {
    if matches!(draw.topology,TriangleTopology::Points) {return Ok(draw);}
    if matches!(draw.topology,TriangleTopology::Lines|TriangleTopology::LineStrip) {
        let count=draw.indices.as_ref().map_or(draw.vertices.len(),Vec::len);
        let strip=matches!(draw.topology,TriangleTopology::LineStrip);
        let segments=if strip {count.saturating_sub(1)} else {count/2};
        if segments*2>MAX_VERTICES as usize {return Err("flat line vertex limit".into());}
        let vertex=|i:usize| &draw.vertices[draw.indices.as_ref().map_or(i,|v|usize::from(v[i]))];
        let mut vertices=Vec::with_capacity(segments*2);
        for i in 0..segments {let j=if strip {i} else {i*2}; let a=vertex(j);let b=vertex(j+1);for v in [a,b] {vertices.push(TlVertex {position:v.position,rhw:v.rhw,diffuse:a.diffuse,specular:v.specular,uv:v.uv});}}
        return Ok(TriangleDraw {topology:TriangleTopology::Lines,vertices,indices:None});
    }
    let count=draw.indices.as_ref().map_or(draw.vertices.len(),Vec::len);
    let triangles=match draw.topology { TriangleTopology::List=>count/3,_=>count.saturating_sub(2) };
    if triangles*3>MAX_VERTICES as usize { return Err("flat shaded draw exceeds vertex limit".into()); }
    let vertex=|i:usize| &draw.vertices[draw.indices.as_ref().map_or(i,|v|usize::from(v[i]))];
    let mut vertices=Vec::with_capacity(triangles*3);
    for i in 0..triangles {
        let ids=match draw.topology {
            TriangleTopology::List=>[i*3,i*3+1,i*3+2],
            TriangleTopology::Strip if i%2==1=>[i+1,i,i+2],
            TriangleTopology::Strip=>[i,i+1,i+2],
            TriangleTopology::Fan=>[0,i+1,i+2],
            _=>unreachable!(),
        };
        let first=vertex(match draw.topology { TriangleTopology::Strip=>i,_=>ids[0] });
        for j in ids {
            let v=vertex(j);
            vertices.push(TlVertex { position:v.position,rhw:v.rhw,diffuse:first.diffuse,specular:first.specular,uv:v.uv });
        }
    }
    Ok(TriangleDraw { topology:TriangleTopology::List,vertices,indices:None })
}

#[test]
fn flat_shade_preserves_geometry_and_uses_first_color() {
    let mut d=DevicePrototype::default();
    assert_eq!(d.get_render_state(9).unwrap(),2);
    d.set_render_state(9,1).unwrap();
    assert_eq!(d.get_render_state(9).unwrap(),1);
    assert!(d.set_render_state(9,3).is_err());
    let draw=TriangleDraw { topology:TriangleTopology::Strip,indices:None,vertices:(0..4).map(|i|TlVertex {position:[i as f32,0.,0.],rhw:1.,diffuse:i,specular:0,uv:[0.,0.]}).collect() };
    let flat=flat_shaded(draw).unwrap();
    assert_eq!(flat.vertices.iter().map(|v|v.diffuse).collect::<Vec<_>>(),vec![0,0,0,1,1,1]);
    assert_eq!(flat.vertices.iter().map(|v|v.position[0] as u32).collect::<Vec<_>>(),vec![0,1,2,2,1,3]);
}

#[test]
fn texture_blend_state_roundtrip() {
    let mut d=DevicePrototype::default();
    for mode in [1,2,3,4,7,8] { d.set_render_state(21,mode).unwrap(); assert_eq!(d.get_render_state(21).unwrap(),mode); }
    assert!(d.set_render_state(21,5).is_err());
    assert_eq!(d.get_render_state(21).unwrap(),8);
}

fn material_clear_color(bytes:&[u8;80])->Result<u32,String> {
    let mut channels=[0u32;4];
    for (i,c) in channels.iter_mut().enumerate() {
        let v=f32::from_le_bytes(bytes[4+i*4..8+i*4].try_into().unwrap());
        if !v.is_finite() { return Err("nonfinite material color".into()); }
        *c=(v.clamp(0.,1.)*255.).round() as u32;
    }
    Ok((channels[3]<<24)|(channels[0]<<16)|(channels[1]<<8)|channels[2])
}
#[test]
fn material_background_color_conversion() {
    let mut b=[0u8;80];
    for (i,v) in [1.0f32,0.5,0.0,1.0].iter().enumerate() { b[4+i*4..8+i*4].copy_from_slice(&v.to_le_bytes()); }
    assert_eq!(material_clear_color(&b).unwrap(),0xffff8000);
}

#[test]
fn neutral_legacy_states_and_dither_roundtrip() {
    let mut d=DevicePrototype::default();
    for (k,v) in [(2,0),(5,0),(6,0),(11,0),(30,0),(33,0),(39,0),(40,0),(4,1),(16,1),(8,3),(12,13),(13,u32::MAX)] {
        d.set_render_state(k,v).unwrap(); assert_eq!(d.get_render_state(k).unwrap(),v);
        assert!(d.set_render_state(k,v^1).is_err());
    }
    d.set_render_state(26,1).unwrap(); assert_eq!(d.get_render_state(26).unwrap(),1);
}

#[test]
fn flat_points_preserve_single_vertex() {
    let draw=TriangleDraw {topology:TriangleTopology::Points,vertices:vec![TlVertex {position:[1.,2.,0.5],rhw:1.,diffuse:0xff123456,specular:0,uv:[0.,0.]}],indices:None};
    let out=flat_shaded(draw).unwrap();assert_eq!(out.vertices.len(),1);assert_eq!(out.vertices[0].diffuse,0xff123456);
}

fn lifetime_neutral_input(kind:ObjectKind,slot:usize)->bool {
    kind == ObjectKind::Device && matches!(slot,23|29|30)
}

#[test]
fn lifetime_neutral_dispatch_is_restricted_to_device_inputs() {
    for kind in [ObjectKind::Direct3D,ObjectKind::Device,ObjectKind::Texture,ObjectKind::Viewport,ObjectKind::Material] {
        for slot in 0..40 {
            assert_eq!(lifetime_neutral_input(kind,slot),kind==ObjectKind::Device && [23,29,30].contains(&slot));
        }
    }
}

#[test]
fn decoded_texture_snapshots_reuse_only_identical_pixels() {
    let mut cache=TextureCache::default();
    let a=cache.decoded_snapshot((1,false),1,1,vec![1,2,3,4]);
    let b=cache.decoded_snapshot((1,false),1,1,vec![1,2,3,4]);
    assert!(std::sync::Arc::ptr_eq(&a,&b));
    let c=cache.decoded_snapshot((1,false),1,1,vec![1,2,3,5]);
    assert_ne!(a.id,c.id);
    assert_eq!(a.rgba,vec![1,2,3,4]);
    assert_ne!(c.id,cache.decoded_snapshot((1,true),1,1,vec![1,2,3,5]).id);
    assert_eq!(cache.decoded_snapshot((2,false),1024,1024,vec![0;4*1024*1024]).id,0);
}

#[test]
fn packed_texture_view_compares_metadata_and_owns_queued_bytes() {
    use std::borrow::Cow;
    let mut raw=vec![0u8;8];
    let old=PackedTexture{width:2,height:2,pitch:4,alpha:false,key:None,raw:Cow::Borrowed(&raw)}.into_owned();
    assert!(old.same_pixels(&PackedTexture{width:2,height:2,pitch:4,alpha:false,key:None,raw:Cow::Borrowed(&raw)}));
    raw[0]=1;
    assert!(!old.same_pixels(&PackedTexture{width:2,height:2,pitch:4,alpha:false,key:None,raw:Cow::Borrowed(&raw)}));
    raw[0]=0;
    assert!(!old.same_pixels(&PackedTexture{width:2,height:2,pitch:4,alpha:false,key:Some((0,0)),raw:Cow::Borrowed(&raw)}));
    assert_eq!(old.raw.as_ref(),&[0u8;8]);
}
