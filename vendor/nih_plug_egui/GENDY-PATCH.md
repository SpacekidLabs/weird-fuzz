# Local patch

Source: https://github.com/robbert-vdh/nih-plug (`nih_plug_egui`) at de421011f41a6d10fc8c7a6084e4f4dee0143683.

`EguiState::set_requested_size` is public, so GENDY's own resize corner can ask the host for a size that keeps the editor's 10:7 shape (upstream's `ResizableWindow` follows the pointer freely and works in egui points, which differ from window pixels once the editor is zoomed). `nih_plug` is a git dependency at the same revision instead of a workspace path. After a resize, the window's new size is given to egui-baseview in physical pixels (upstream passed the logical size as `PhySize`, so on a Retina screen the view drew into a quarter of the window). The new size is stored before the host is asked: the host reads it while answering (VST3 `onSize`, CLAP, the standalone), and upstream stored it afterwards, so hosts got the old size and Live refused the resize. Nothing else is changed.

MULTI 0.0.18, ODD DIODE too: the editor no longer calls `request_repaint()` on every frame (upstream: "for now, just always redraw"), only during the first second after opening (so a window opened unmapped is never blank). After that the plugin's own `request_repaint_after` sets the frame rate (MULTI: 25 a second); input still repaints at once.
