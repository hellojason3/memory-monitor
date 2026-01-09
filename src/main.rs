use sysinfo::{System, ProcessesToUpdate, Pid};
use log::{info, warn, error};
use std::fs::{self, File};
use std::io::{BufRead, BufReader, Write};
use std::path::Path;

const SWAP_FREE_THRESHOLD_MB: u64 = 1024;
const CHECK_INTERVAL_SECONDS: u64 = 1;
const CONSECUTIVE_OVER_LIMIT: u8 = 3;
const REBOOT_LOG_DIR: &str = "/var/log/monitor";
const TOP_PROCESSES_COUNT: usize = 10;

fn is_thread(pid: Pid) -> bool {
    let pid_u32 = pid.as_u32();
    let status_path = format!("/proc/{}/status", pid_u32);

    let Ok(file) = File::open(&status_path) else {
        return false;
    };

    let reader = BufReader::new(file);
    for line in reader.lines().map_while(Result::ok) {
        if let Some(tgid_str) = line.strip_prefix("Tgid:")
            && let Ok(tgid) = tgid_str.trim().parse::<u32>()
        {
            return tgid != pid_u32;
        }
    }
    false
}

fn main() {
    env_logger::Builder::from_default_env()
        .filter_level(log::LevelFilter::Info)
        .init();

    info!("Swap 监控服务启动，剩余阈值: {}MB，检查间隔: {}秒",
        SWAP_FREE_THRESHOLD_MB, CHECK_INTERVAL_SECONDS);

    let mut sys = System::new_all();
    let mut consecutive_count = 0;

    loop {
        sys.refresh_memory();

        let total_memory = sys.total_memory();
        let used_memory = sys.used_memory();
        let total_swap = sys.total_swap();
        let used_swap = sys.used_swap();
        let free_swap = total_swap - used_swap;

        const MB: u64 = 1024 * 1024;
        let used_memory_mb = used_memory / MB;
        let total_memory_mb = total_memory / MB;
        let total_swap_mb = total_swap / MB;
        let used_swap_mb = used_swap / MB;
        let free_swap_mb = free_swap / MB;

        info!("内存: {}MB / {}MB | Swap: {}MB / {}MB，剩余: {}MB",
            used_memory_mb, total_memory_mb, used_swap_mb, total_swap_mb, free_swap_mb);

        if free_swap_mb < SWAP_FREE_THRESHOLD_MB {
            consecutive_count += 1;
            warn!("Swap 剩余空间不足！({}/{})", consecutive_count, CONSECUTIVE_OVER_LIMIT);

            if consecutive_count >= CONSECUTIVE_OVER_LIMIT {
                trigger_reboot();
            }
        } else {
            consecutive_count = 0;
        }

        std::thread::sleep(std::time::Duration::from_secs(CHECK_INTERVAL_SECONDS));
    }
}

fn trigger_reboot() {
    error!("Swap 持续不足，触发系统重启...");

    let mut sys = System::new_all();
    sys.refresh_memory();
    sys.refresh_processes(ProcessesToUpdate::All, true);

    const MB: u64 = 1024 * 1024;
    let total_memory_mb = sys.total_memory() / MB;
    let used_memory_mb = sys.used_memory() / MB;
    let total_swap_mb = sys.total_swap() / MB;
    let used_swap_mb = sys.used_swap() / MB;
    let free_swap_mb = (sys.total_swap() - sys.used_swap()) / MB;

    let mut processes: Vec<_> = sys.processes()
        .values()
        .filter(|p| !is_thread(p.pid()))
        .collect();
    processes.sort_by_key(|b| std::cmp::Reverse(b.memory()));
    let top_processes = &processes[..TOP_PROCESSES_COUNT.min(processes.len())];

    let timestamp_filename = chrono::Local::now().format("%Y%m%d_%H%M%S");
    let log_path = format!("{}/reboot_{}.log", REBOOT_LOG_DIR, timestamp_filename);

    let mut log_content = String::new();

    // 标题
    log_content.push_str("╔════════════════════════════════════════════════════════════╗\n");
    log_content.push_str("║           系统重启触发 - 内存快照报告                        ║\n");
    log_content.push_str("╚════════════════════════════════════════════════════════════╝\n\n");

    // 时间
    let timestamp = chrono::Local::now().format("%Y-%m-%d %H:%M:%S");
    log_content.push_str(&format!("📅 触发时间: {}\n\n", timestamp));

    // 内存状态
    log_content.push_str("┌─────────────────────────────────────────────────────────────┐\n");
    log_content.push_str("│  内存状态                                                  │\n");
    log_content.push_str("├─────────────────────────────────────────────────────────────┤\n");
    log_content.push_str(&format!("│  物理内存: {:>8} MB / {:>8} MB ({:>5.1}%)               │\n",
        used_memory_mb, total_memory_mb,
        (used_memory_mb as f64 / total_memory_mb as f64 * 100.0)
    ));
    log_content.push_str(&format!("│  Swap:     {:>8} MB / {:>8} MB (剩余: {:>6} MB)        │\n",
        used_swap_mb, total_swap_mb, free_swap_mb
    ));
    log_content.push_str("└─────────────────────────────────────────────────────────────┘\n\n");

    // 进程列表
    log_content.push_str("┌─────────────────────────────────────────────────────────────┐\n");
    log_content.push_str(&format!("│  TOP {} 内存占用进程                                         │\n", TOP_PROCESSES_COUNT));
    log_content.push_str("├────────┬──────────────┬────────────┬─────────────────────────┤\n");
    log_content.push_str("│  排名  │  PID         │  内存(MB)  │  命令                   │\n");
    log_content.push_str("├────────┼──────────────┼────────────┼─────────────────────────┤\n");

    for (idx, proc) in top_processes.iter().enumerate() {
        let pid = proc.pid().as_u32();
        let memory_mb = proc.memory() / MB;
        let name = proc.name().to_string_lossy();
        let cmd = proc.exe()
            .map(|p| p.to_string_lossy().to_string())
            .unwrap_or_else(|| name.to_string());

        let cmd_display = if cmd.len() > 23 {
            format!("{}...", &cmd[..20])
        } else {
            cmd
        };

        log_content.push_str(&format!("│  {:>4}  │  {:>10}  │  {:>8}  │  {:<23} │\n",
            idx + 1, pid, memory_mb, cmd_display
        ));
    }

    log_content.push_str("└────────┴──────────────┴────────────┴─────────────────────────┘\n\n");

    // 详细进程信息
    log_content.push_str("┌─────────────────────────────────────────────────────────────┐\n");
    log_content.push_str("│  进程详细信息                                              │\n");
    log_content.push_str("└─────────────────────────────────────────────────────────────┘\n\n");

    for (idx, proc) in top_processes.iter().enumerate() {
        let pid = proc.pid().as_u32();
        let memory_mb = proc.memory() / MB;
        let virtual_memory_mb = proc.virtual_memory() / MB;
        let name = proc.name().to_string_lossy();

        let cmd_args: Vec<String> = proc.cmd()
            .iter()
            .map(|s| s.to_string_lossy().to_string())
            .collect();
        let cmd = if cmd_args.is_empty() {
            "(N/A)".to_string()
        } else {
            cmd_args.join(" ")
        };

        let exe_path = proc.exe()
            .map(|p| p.to_string_lossy().to_string())
            .unwrap_or_else(|| "(N/A)".to_string());

        log_content.push_str(&format!("【进程 #{}】\n", idx + 1));
        log_content.push_str(&format!("  PID:          {}\n", pid));
        log_content.push_str(&format!("  名称:         {}\n", name));
        log_content.push_str(&format!("  内存占用:     {} MB\n", memory_mb));
        log_content.push_str(&format!("  虚拟内存:     {} MB\n", virtual_memory_mb));
        log_content.push_str(&format!("  CPU 使用:     {:.1}%\n", proc.cpu_usage()));
        log_content.push_str(&format!("  状态:         {:?}\n", proc.status()));
        log_content.push_str(&format!("  可执行文件:   {}\n", exe_path));
        log_content.push_str(&format!("  命令行:       {}\n", cmd));
        log_content.push('\n');
    }

    log_content.push_str("═══════════════════════════════════════════════════════════════\n");

    if let Err(e) = write_reboot_snapshot(&log_path, &log_content) {
        error!("写入重启日志失败: {}", e);
    } else {
        error!("重启快照已记录到: {}", log_path);
    }

    // 执行重启
    use std::process::Command;

    let result = Command::new("systemctl")
        .arg("reboot")
        .spawn();

    match result {
        Ok(_) => {
            error!("重启命令已执行，等待系统重启...");
            std::thread::sleep(std::time::Duration::from_secs(60));
        }
        Err(e) => {
            error!("systemctl reboot 失败: {}，尝试备用方案", e);

            #[cfg(target_os = "linux")]
            unsafe {
                use libc::{reboot, LINUX_REBOOT_CMD_RESTART};
                if reboot(LINUX_REBOOT_CMD_RESTART) == 0 {
                    error!("直接系统调用重启成功");
                } else {
                    error!("重启失败: {}", std::io::Error::last_os_error());
                }
            }
        }
    }
}

fn write_reboot_snapshot(path: &str, content: &str) -> std::io::Result<()> {
    if let Some(parent) = Path::new(path).parent() {
        fs::create_dir_all(parent)?;
    }

    let mut file = File::create(path)?;
    file.write_all(content.as_bytes())?;
    file.flush()
}
