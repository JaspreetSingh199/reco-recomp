
impl Drop for Window {
    fn drop(&mut self) {
        unsafe { recoil_window_close() };
    }
}

