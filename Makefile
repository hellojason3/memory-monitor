.PHONY: install uninstall

install:
	cargo build --release
	sudo mkdir -p /opt/monitor
	sudo cp target/release/monitor /opt/monitor/
	sudo cp monitor.service /etc/systemd/system/
	# 创建重启日志目录并设置权限
	sudo mkdir -p /var/log/monitor
	sudo chown root:root /var/log/monitor
	sudo chmod 755 /var/log/monitor
	sudo systemctl daemon-reload
	sudo systemctl enable monitor
	sudo systemctl start monitor
	@echo "安装完成！"
	@echo "查看状态: sudo systemctl status monitor"
	@echo "查看运行日志: sudo journalctl -u monitor -f"
	@echo "查看重启快照: sudo ls -la /var/log/monitor/"

uninstall:
	sudo systemctl stop monitor || true
	sudo systemctl disable monitor || true
	sudo rm -f /etc/systemd/system/monitor.service
	sudo systemctl daemon-reload
	sudo rm -rf /opt/monitor
	# 保留重启日志目录，如需删除请手动执行: sudo rm -rf /var/log/monitor
	@echo "卸载完成！"
	@echo "重启日志保留在: /var/log/monitor/"
