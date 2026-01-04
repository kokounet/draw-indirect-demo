use std::io::Write;

pub fn init() {
    thread_local! {
        static START_TIME: std::time::Instant = std::time::Instant::now();
        static THREAD_NAME: &'static str = std::thread::current()
            .name()
            .unwrap_or("<unnamed>")
            .to_string()
            .leak();
    }

    env_logger::builder()
        .format(|buf, record| {
            // Timestamp with millisecond precision
            let now = chrono::Local::now();
            write!(
                buf,
                "[{}.{:03}]",
                now.format("%H:%M:%S"),
                now.timestamp_subsec_millis()
            )?;
            write!(buf, "[{}]", THREAD_NAME.with(|name| *name))?;

            // Preserve env_logger's default level colors
            let style = buf.default_level_style(record.level());
            let level = record.level();

            let module = record.module_path().unwrap_or("<unknown>");

            writeln!(
                buf,
                "[{style}{level:<5}{style:#}][{module}] {}",
                record.args(),
            )
        })
        .init();
}
