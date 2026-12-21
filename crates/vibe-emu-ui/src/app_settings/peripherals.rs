//! Serial device selection, validation and connection controls.
use super::*;

fn port(text: &str) -> Option<u16> {
    let digits = text.trim();
    if !digits.bytes().all(|b| b.is_ascii_digit()) {
        return None;
    }
    digits.parse().ok().filter(|n| *n != 0)
}

impl VibeEmuApp {
    pub(super) fn draw_peripherals(&mut self, ui: &mut egui::Ui) {
        let before = self.serial_peripheral;
        let columns = PropertyColumns::new(
            ui,
            &[
                "Serial device",
                "Status",
                "Host",
                "Port",
                "Device",
                "P2P port",
                "Primary DNS",
                "Secondary DNS",
                "Relay",
            ],
        );
        columns.grid("serial_connection").show(ui, |ui| {
            choice(
                ui,
                "Serial device",
                &mut self.serial_peripheral,
                &[
                    (SerialPeripheral::None, "None"),
                    (SerialPeripheral::MobileAdapter, "Mobile Adapter"),
                    (SerialPeripheral::LinkCable, "Link Cable (Network)"),
                ],
            );
        });
        if before != self.serial_peripheral {
            self.disconnect_serial_peripheral();
            self.activate_serial_peripheral();
            self.persist_serial_settings();
        }
        match self.serial_peripheral {
            SerialPeripheral::LinkCable => self.network_settings(ui, columns),
            SerialPeripheral::MobileAdapter => self.adapter_settings(ui, columns),
            SerialPeripheral::None => {
                ui.weak("Select a device to connect through the Game Boy serial port.");
            }
        }
    }

    fn network_settings(&mut self, ui: &mut egui::Ui, columns: PropertyColumns) {
        ui.separator();
        let disconnected = !self.link.status().in_use();
        let status = self.link.status();
        let label = self.link_label();
        let mut changed = false;
        columns.grid("cable_fields").show(ui, |ui| {
            ui.label("Status");
            if let LinkStatus::Listening { port } = status {
                ui.strong(format!("Listening on port {port}"));
            } else {
                ui.strong(label);
            }
            ui.end_row();
            if status.connected() || matches!(status, LinkStatus::Listening { .. }) {
                return;
            }
            for (name, field, width) in [
                ("Host", &mut self.link_host, 185.0),
                ("Port", &mut self.link_port, 80.0),
            ] {
                ui.label(name);
                changed |= ui
                    .add_enabled(disconnected, desktop::entry(field).desired_width(width))
                    .changed();
                ui.end_row();
            }
        });
        if !disconnected {
            let (stop, help) = match status {
                LinkStatus::Listening { .. } => (
                    "Stop listening",
                    "On the other device, enter this computer’s local IP address and the same port, then choose Connect.",
                ),
                LinkStatus::Connecting => ("Cancel connection", "Waiting for the other player…"),
                _ => (
                    "Disconnect",
                    "Both players need to resume. Disconnect before using save states.",
                ),
            };
            ui.weak(help);
            if ui.button(stop).clicked() {
                self.disconnect_serial_peripheral();
            }
            return;
        }
        if changed {
            self.persist_serial_settings();
        }
        let number = port(&self.link_port);
        let request = |listen| {
            number.and_then(|port| network_link::Request::network(listen, &self.link_host, port))
        };
        let listen_request = request(true);
        let connect_request = request(false);
        if number.is_none() {
            ui.colored_label(
                ui.visuals().error_fg_color,
                "Enter a port between 1 and 65535.",
            );
        }
        if !self.link_host.trim().is_empty() && number.is_some() && connect_request.is_none() {
            ui.colored_label(
                ui.visuals().error_fg_color,
                "Enter a host name or IP address without spaces.",
            );
        }
        if let LinkStatus::Error(message) = self.link.status() {
            ui.colored_label(ui.visuals().error_fg_color, message);
        }
        let loaded = self.current_rom_path.is_some();
        if !loaded {
            ui.weak("Open a game before starting a link.");
        }
        ui.horizontal_wrapped(|ui| {
            let enabled = loaded
                && self.loading.is_none()
                && self.states.pending.is_none()
                && number.is_some();
            let listen = ui
                .add_enabled(enabled, egui::Button::new("Listen"))
                .clicked();
            let connect = ui
                .add_enabled(
                    enabled && connect_request.is_some(),
                    egui::Button::new("Connect"),
                )
                .clicked();
            if let Some(request) = if listen {
                listen_request
            } else if connect {
                connect_request
            } else {
                None
            } {
                let paused = self.local_pause();
                self.link.start(request, paused);
            }
        });
        ui.weak("On a trusted network, choose Listen on one device. On the other, enter its IP address and port, then choose Connect.");
        ui.weak("Use 127.0.0.1 for two copies on this computer.");
    }

    fn adapter_settings(&mut self, ui: &mut egui::Ui, columns: PropertyColumns) {
        use MobileAdapterDevice::*;
        ui.separator();
        let settings = &mut self.ui_config.serial.mobile;
        columns.grid("mobile_fields").show(ui, |ui| {
            choice(
                ui,
                "Device",
                &mut settings.mobile_device,
                &[
                    (Blue, "Blue"),
                    (Yellow, "Yellow"),
                    (Green, "Green"),
                    (Red, "Red"),
                ],
            );
            ui.label("P2P port");
            ui.add(egui::DragValue::new(&mut settings.mobile_p2p_port).range(1..=65535));
            ui.end_row();
            for (label, field) in [
                ("Primary DNS", &mut settings.mobile_dns1),
                ("Secondary DNS", &mut settings.mobile_dns2),
                ("Relay", &mut settings.mobile_relay),
            ] {
                ui.label(label);
                ui.add(
                    desktop::entry(field)
                        .desired_width(185.0)
                        .hint_text("IP or IP:port"),
                );
                ui.end_row();
            }
        });
        ui.checkbox(&mut settings.mobile_unmetered, "Unmetered");
        if ui.button("Apply and reconnect").clicked() {
            self.connect_mobile_adapter();
            if self.mobile_error.is_none() {
                self.persist_serial_settings();
            }
        }
        if let Some(error) = &self.mobile_error {
            ui.colored_label(ui.visuals().error_fg_color, error);
        }
        if let Some(adapter) = &self.mobile_adapter
            && let Ok(adapter) = adapter.lock()
            && let Some(number) = adapter.phone_number()
        {
            ui.label(format!("Phone number: {number}"));
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn cable_port_is_validated_before_connecting() {
        for text in ["", "0", "65536", "3.2", "host:10", "+1"] {
            assert_eq!(port(text), None);
        }
        assert_eq!(port(" 5000 "), Some(5000));
        assert_eq!(port("65535"), Some(u16::MAX));
    }
}
