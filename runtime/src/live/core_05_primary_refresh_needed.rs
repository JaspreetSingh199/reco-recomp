
fn primary_refresh_needed(last:Option<(u32,u64,Instant)>,primary:u32,copies:u64,now:Instant)->bool {
    last.is_none_or(|(p,c,t)| p!=primary || c!=copies || now.saturating_duration_since(t)>=Duration::from_millis(16))
}
#[test]
fn uncapped_refresh_coalesces_only_unchanged_copy_generation() {
    let now=Instant::now();
    let last=Some((1,10,now));
    assert!(!primary_refresh_needed(last,1,10,now+Duration::from_millis(2)));
    assert!(primary_refresh_needed(last,1,11,now));
    assert!(primary_refresh_needed(last,2,10,now));
    assert!(primary_refresh_needed(last,1,10,now+Duration::from_millis(16)));
    assert!(primary_refresh_needed(None,1,10,now));
}
