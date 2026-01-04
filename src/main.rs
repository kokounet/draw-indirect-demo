mod app;
mod logging;
mod render;

use crate::app::App;

fn main() -> anyhow::Result<()> {
    logging::init();

    let event_loop = winit::event_loop::EventLoop::new()?;
    event_loop.set_control_flow(winit::event_loop::ControlFlow::Poll);

    let mut app = App::default();
    event_loop.run_app(&mut app)?;
    Ok(())
}
