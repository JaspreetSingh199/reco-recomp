

// Semantic anchor points are explicit. The generic sprite dispatcher does not
// know the layout of its owner; for interior sprites preserve the local center,
// not an inferred screen quadrant. A small edge margin is the only provisional
// screen-relative hint. This remains an opt-in sprite experiment, not menu DPI.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum UiAxisAnchor {
    Start,
    Center,
    End,
    LocalCenter,
}

fn ui_anchor_coordinate(start: i32, end: i32, limit: i32, anchor: UiAxisAnchor) -> i32 {
    match anchor {
        UiAxisAnchor::Start => 0,
        UiAxisAnchor::Center => limit / 2,
        UiAxisAnchor::End => limit,
        UiAxisAnchor::LocalCenter => start + (end - start) / 2,
    }
}

pub(crate) fn ui_anchored_rect(rect: (i32,i32,i32,i32), width: i32, height: i32, scale: u32,
    horizontal: UiAxisAnchor, vertical: UiAxisAnchor) -> Result<(i32,i32,i32,i32), String>
{
    let (l,t,r,b) = rect;
    if width <= 0 || height <= 0 || l < 0 || t < 0 || r > width || b > height || l >= r || t >= b {
        return Err("invalid UI sprite bounds".into());
    }
    let (l,r) = ui_scale_axis(l,r,ui_anchor_coordinate(l,r,width,horizontal),scale)?;
    let (t,b) = ui_scale_axis(t,b,ui_anchor_coordinate(t,b,height,vertical),scale)?;
    // Never translate a scaled rectangle to force it onto the screen. That
    // loses the layout anchor and can displace menu controls from hitboxes.
    if l < 0 || t < 0 || r > width || b > height {
        return Err("scaled sprite would exceed target".into());
    }
    Ok((l,t,r,b))
}

pub(crate) fn ui_sprite_rect(rect: (i32,i32,i32,i32), width: i32, height: i32, scale: u32)
    -> Result<(i32,i32,i32,i32), String>
{
    let (l,t,r,b) = rect;
    if width <= 0 || height <= 0 || l < 0 || t < 0 || r > width || b > height || l >= r || t >= b {
        return Err("invalid UI sprite bounds".into());
    }
    let edge = |start: i32, end: i32, limit: i32| {
        let far = limit - end;
        if start <= 32 && start < far { UiAxisAnchor::Start }
        else if far <= 32 && far < start { UiAxisAnchor::End }
        else { UiAxisAnchor::LocalCenter }
    };
    ui_anchored_rect(rect,width,height,scale,edge(l,r,width),edge(t,b,height))
}

#[test]
fn ui_sprite_rect_anchors_and_identity() {
    assert_eq!(ui_sprite_rect((10,970,110,1070),1920,1080,200).unwrap(),(20,860,220,1060));
    assert_eq!(ui_sprite_rect((1810,970,1910,1070),1920,1080,200).unwrap(),(1700,860,1900,1060));
    assert_eq!(ui_sprite_rect((910,10,1010,30),1920,1080,200).unwrap(),(860,20,1060,60));
    assert_eq!(ui_sprite_rect((17,29,100,80),1920,1080,100).unwrap(),(17,29,100,80));
}

#[test]
fn ui_sprite_rect_interior_trace_stays_near_original_position() {
    // Actual 1080p trace previously mapped this sprite to x=0, y=288.
    assert_eq!(ui_sprite_rect((412,414,559,443),1920,1080,200).unwrap(),(339,400,633,458));
    assert_eq!(ui_sprite_rect((141,231,314,248),1920,1080,200).unwrap(),(55,223,401,257));
    assert!(ui_sprite_rect((40,40,120,80),160,100,300).is_err());
    assert_eq!(ui_anchored_rect((910,10,1010,30),1920,1080,200,UiAxisAnchor::Center,UiAxisAnchor::Start).unwrap(),(860,20,1060,60));
    assert_eq!(ui_anchored_rect((1810,970,1910,1070),1920,1080,200,UiAxisAnchor::End,UiAxisAnchor::End).unwrap(),(1700,860,1900,1060));
}
