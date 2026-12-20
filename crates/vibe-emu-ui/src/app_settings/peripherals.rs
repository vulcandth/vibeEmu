//! Serial device selection, validation and connection controls.
use super::*;

fn port(text: &str) -> Option<u16> {
    text.trim().parse().ok().filter(|n| *n != 0)
}

impl VibeEmuApp {
    pub(super) fn draw_peripherals(&mut self, ui: &mut egui::Ui) {
        let before = self.serial_peripheral;
        properties("serial_connection").show(ui, |ui| {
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
            SerialPeripheral::LinkCable => self.network_settings(ui),
            SerialPeripheral::MobileAdapter => self.adapter_settings(ui),
            SerialPeripheral::None => {
                ui.weak("Select a device to connect through the Game Boy serial port.");
            }
        }
    }

    fn network_settings(&mut self, ui: &mut egui::Ui) {
        ui.separator();
        let disconnected = matches!(self.link_cable_state, LinkCableState::Disconnected);
        let status = match self.link_cable_state {
            LinkCableState::Disconnected => "Disconnected",
            LinkCableState::Listening => "Listening…",
            LinkCableState::Connecting => "Connecting…",
            LinkCableState::Connected => "Connected",
        };
        let mut changed = false;
        properties("cable_fields").show(ui, |ui| {
            ui.label("Status");
            ui.strong(status);
            ui.end_row();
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
        if changed {
            self.persist_serial_settings();
        }
        let number = port(&self.link_port);
        let host = self.link_host.trim();
        if number.is_none() {
            ui.colored_label(
                ui.visuals().error_fg_color,
                "Enter a port between 1 and 65535.",
            );
        }
        let Some(link) = &self.link else {
            return;
        };
        let tx = &link.commands;
        ui.horizontal_wrapped(|ui| {
            let enabled = disconnected && number.is_some();
            let listen = ui
                .add_enabled(enabled, egui::Button::new("Listen"))
                .clicked();
            let connect = ui
                .add_enabled(enabled && !host.is_empty(), egui::Button::new("Connect"))
                .clicked();
            let stop = ui
                .add_enabled(!disconnected, egui::Button::new("Disconnect"))
                .clicked();
            if stop {
                let _ = tx.send(LinkCommand::Disconnect);
                self.link_cable_state = LinkCableState::Disconnected;
            } else if let Some(port) = number {
                if listen && tx.send(LinkCommand::Listen { port }).is_ok() {
                    self.link_cable_state = LinkCableState::Listening;
                }
                if connect
                    && tx
                        .send(LinkCommand::Connect {
                            host: host.to_owned(),
                            port,
                        })
                        .is_ok()
                {
                    self.link_cable_state = LinkCableState::Connecting;
                }
            }
        });
        ui.weak("Listen on one emulator, then connect to its host and port from the other.");
    }

    fn adapter_settings(&mut self, ui: &mut egui::Ui) {
        use MobileAdapterDevice::*;
        ui.separator();
        let settings = &mut self.ui_config.serial.mobile;
        properties("mobile_fields").show(ui, |ui| {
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
        for text in ["", "0", "65536", "3.2", "host:10"] {
            assert_eq!(port(text), None);
        }
        assert_eq!(port(" 5000 "), Some(5000));
        assert_eq!(port("65535"), Some(u16::MAX));
    }
}
