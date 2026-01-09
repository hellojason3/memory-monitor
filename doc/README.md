# Swap 监控服务 (Monitor)

一个用 Rust 编写的系统服务，用于监控系统 Swap 使用情况，当 Swap 剩余空间低于阈值时自动触发系统重启，并记录详细的内存快照日志。

## 功能特性

- **实时监控**：每秒检查一次系统 Swap 使用情况
- **自动重启**：当 Swap 剩余空间低于 1GB 且连续 3 次检测到时触发系统重启
- **内存快照**：重启前自动记录详细的内存状态和 Top 10 进程信息
- **防抖机制**：连续多次检测才触发，避免误判
- **进程过滤**：准确识别进程（排除线程），获取真实的内存占用排名
- **可靠重启**：提供双重重启机制（systemctl + 内核系统调用）

## 系统要求

- Linux 操作系统
- systemd
- Rust 1.70+ (仅编译时需要)

## 安装

### 使用 Makefile 安装（推荐）

```bash
# 克隆或进入项目目录
cd /path/to/monitor

# 一键安装
sudo make install
```

安装脚本会自动完成以下操作：
1. 编译 release 版本
2. 创建安装目录 `/opt/monitor/`
3. 创建日志目录 `/var/log/monitor/`
4. 安装 systemd 服务文件
5. 启用并启动服务

### 手动安装

```bash
# 1. 编译
cargo build --release

# 2. 创建目录
sudo mkdir -p /opt/monitor
sudo mkdir -p /var/log/monitor

# 3. 复制程序
sudo cp target/release/monitor /opt/monitor/

# 4. 安装服务
sudo cp monitor.service /etc/systemd/system/

# 5. 启动服务
sudo systemctl daemon-reload
sudo systemctl enable monitor
sudo systemctl start monitor
```

## 配置

配置项在源码 `src/main.rs` 中定义：

| 配置项 | 默认值 | 说明 |
|--------|--------|------|
| `SWAP_FREE_THRESHOLD_MB` | 1024 | Swap 剩余阈值（MB），低于此值触发告警 |
| `CHECK_INTERVAL_SECONDS` | 1 | 检查间隔（秒） |
| `CONSECUTIVE_OVER_LIMIT` | 3 | 连续几次超过阈值才重启（防抖） |
| `TOP_PROCESSES_COUNT` | 10 | 记录前 N 个内存占用进程 |
| `REBOOT_LOG_DIR` | /var/log/monitor | 重启快照日志目录 |

修改配置后需要重新编译安装。

## 使用

### 服务管理

```bash
# 查看服务状态
sudo systemctl status monitor

# 启动服务
sudo systemctl start monitor

# 停止服务
sudo systemctl stop monitor

# 重启服务
sudo systemctl restart monitor

# 禁用开机自启
sudo systemctl disable monitor

# 启用开机自启
sudo systemctl enable monitor
```

### 日志查看

```bash
# 查看实时运行日志
sudo journalctl -u monitor -f

# 查看最近 100 条日志
sudo journalctl -u monitor -n 100

# 查看重启快照文件列表
sudo ls -la /var/log/monitor/

# 查看某个重启快照
sudo cat /var/log/monitor/reboot_20260109_154408.log
```

### 卸载

```bash
sudo make uninstall
```

手动卸载：

```bash
sudo systemctl stop monitor
sudo systemctl disable monitor
sudo rm /etc/systemd/system/monitor.service
sudo systemctl daemon-reload
sudo rm -rf /opt/monitor
# 日志目录保留，如需删除：
# sudo rm -rf /var/log/monitor
```

## 日志格式

### 运行日志 (journalctl)

```
[2026-01-09T15:44:08Z INFO  monitor] Swap 监控服务启动，剩余阈值: 1024MB，检查间隔: 1秒
[2026-01-09T15:44:08Z INFO  monitor] 内存: 95000MB / 104520MB | Swap: 3500MB / 4095MB，剩余: 595MB
[2026-01-09T15:44:09Z WARN  monitor] Swap 剩余空间不足！(1/3)
[2026-01-09T15:44:10Z ERROR monitor] Swap 持续不足，触发系统重启...
```

### 重启快照日志 (/var/log/monitor/reboot_*.log)

```
╔════════════════════════════════════════════════════════════╗
║           系统重启触发 - 内存快照报告                        ║
╚════════════════════════════════════════════════════════════╝

📅 触发时间: 2026-01-09 15:44:08

┌─────────────────────────────────────────────────────────────┐
│  内存状态                                                  │
├─────────────────────────────────────────────────────────────┤
│  物理内存:    95000 MB / 104520 MB ( 90.9%)               │
│  Swap:         3500 MB /   4095 MB (剩余:    595 MB)        │
└─────────────────────────────────────────────────────────────┘

┌─────────────────────────────────────────────────────────────┐
│  TOP 10 内存占用进程                                         │
├────────┬──────────────┬────────────┬─────────────────────────┤
│  排名  │  PID         │  内存(MB)  │  命令                   │
├────────┼──────────────┼────────────┼─────────────────────────┤
│     1  │      123456  │      8192  │  /usr/lib/firefox       │
│     2  │      234567  │      4096  │  /opt/code/code         │
...

【进程 #1】
  PID:          123456
  名称:         firefox
  内存占用:     8192 MB
  虚拟内存:     16384 MB
  CPU 使用:     15.2%
  状态:         Sleep
  可执行文件:   /usr/lib/firefox/firefox
  命令行:       /usr/lib/firefox/firefox

...
```

## 工作原理

1. **内存监控**：通过读取 `/proc/meminfo` 获取系统内存和 Swap 使用情况
2. **进程列表**：通过 `/proc` 获取所有进程信息
3. **线程过滤**：读取 `/proc/[pid]/status` 中的 `Tgid` 字段过滤掉线程
4. **重启机制**：
   - 主方案：`systemctl reboot` (systemd 系统)
   - 备用方案：`libc::reboot()` 系统调用 (极端情况下)

## 故障排查

### 服务无法启动

```bash
# 查看详细错误
sudo journalctl -u monitor -n 50

# 检查权限
ls -la /opt/monitor/monitor
ls -la /var/log/monitor/
```

### 重启日志未生成

```bash
# 检查日志目录权限
ls -la /var/log/monitor/

# 手动创建目录并设置权限
sudo mkdir -p /var/log/monitor
sudo chmod 755 /var/log/monitor
```

### 重启命令失败

服务需要以 root 权限运行才能执行重启。确保服务配置中 `User=root`。

## 开发

```bash
# 编译
cargo build --release

# 运行（前台，用于调试）
./target/release/monitor

# 代码检查
cargo clippy

# 测试
cargo test
```

## License

MIT
