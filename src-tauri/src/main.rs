// Prevents additional console window on Windows in release, DO NOT REMOVE!!
#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

fn main() {
    // 进程起点：用于“启动到可交互”实测（前端首屏完成后调用 ui_ready 命令回报毫秒数）
    gws_lib::mark_process_start();
    gws_lib::run()
}
