//! Serial device selection, validation and connection controls.
use super::*;
use std::net::{IpAddr, Ipv4Addr};

// Match Android's address picker. Local enumeration needs neither a route
// to the internet nor a network probe. Never auto-select a VPN or VM.
fn private_addresses(ips: impl Iterator<Item = IpAddr>) -> Vec<Ipv4Addr> {
    let mut addresses: Vec<_> = ips
        .filter_map(|ip| match ip {
            IpAddr::V4(addr) if addr.is_private() => Some(addr),
            _ => None,
        })
        .collect();
    addresses.sort_unstable();
    addresses.dedup();
    addresses
}

fn address_menu(ui: &mut egui::Ui) {
    // Only query on demand. Keep the list stable while the menu is open.
    let id = ui.make_persistent_id("host_addresses");
    let mut open = false;
    desktop::menu::menu_button(ui, "Copy IP address", |ui| {
        open = true;
        let addresses = ui.data_mut(|d| {
            d.get_temp_mut_or_insert_with(id, || {
                if_addrs::get_if_addrs()
                    .map(|list| {
                        private_addresses(list.iter().filter(|i| i.is_oper_up()).map(|i| i.ip()))
                    })
                    .ok()
            })
            .clone()
        });
        match addresses {
            None => {
                ui.weak("Could not read network addresses");
            }
            Some(list) if list.is_empty() => {
                ui.weak("No private IPv4 address");
            }
            Some(list) => {
                for addr in list {
                    if ui.button(addr.to_string()).clicked() {
                        ui.ctx().copy_text(addr.to_string());
                        ui.close();
                    }
                }
            }
        }
    });
    if !open {
        ui.data_mut(|d| d.remove::<Option<Vec<Ipv4Addr>>>(id));
    }
}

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
                    (SerialPeripheral::Printer, "Game Boy Printer"),
                    (SerialPeripheral::MobileAdapter, "Mobile Adapter"),
                    (SerialPeripheral::LinkCable, "Link Cable (Network)"),
                    (SerialPeripheral::FourPlayer, "Four Player Adapter"),
                ],
            );
        });
        if before != self.serial_peripheral {
            self.disconnect_serial_peripheral();
            self.activate_serial_peripheral();
            self.persist_serial_settings();
        }
        match self.serial_peripheral {
            SerialPeripheral::LinkCable | SerialPeripheral::FourPlayer => {
                self.network_settings(ui, columns)
            }
            SerialPeripheral::Printer => self.printer_settings(ui),
            SerialPeripheral::MobileAdapter => self.adapter_settings(ui, columns),
            SerialPeripheral::None => {}
        }
    }

    fn network_settings(&mut self, ui: &mut egui::Ui, columns: PropertyColumns) {
        ui.separator();
        let disconnected = !self.link.status().in_use();
        let status = self.link.status();
        let label = self.link_label();
        let four = self.serial_peripheral == SerialPeripheral::FourPlayer;
        let fields = &mut self.ui_config.serial;
        let (host, number) = if four {
            (&mut fields.room_host, &mut fields.room_port)
        } else {
            (&mut fields.link_host, &mut fields.link_port)
        };
        let mut changed = false;
        columns.grid("cable_fields").show(ui, |ui| {
            ui.label("Status");
            if let LinkStatus::Room(room) = status {
                ui.strong(if room.playing { "In game" } else { "Lobby" });
                ui.end_row();
                if room.number() == 1 {
                    ui.label("Port");
                    ui.label(room.port.to_string());
                    ui.end_row();
                }
                for (i, state) in room.seats().into_iter().enumerate() {
                    let you = usize::from(room.number()) == i + 1;
                    let title = format!("Player {}", i + 1);
                    if you {
                        ui.strong(format!("{title} (you)"));
                    } else {
                        ui.label(title);
                    }
                    let response = ui.label(state);
                    match state {
                        "Connected" => {
                            response.on_hover_text("The game has not answered the adapter yet.");
                        }
                        "Ready" => {
                            response.on_hover_text("The game has answered the adapter.");
                        }
                        _ => {}
                    }
                    ui.end_row();
                }
                return;
            }
            if let LinkStatus::Listening { port } = status {
                ui.strong(format!("Listening on port {port}"));
            } else {
                ui.strong(label);
            }
            ui.end_row();
            if status.connected() || matches!(status, LinkStatus::Listening { .. }) {
                return;
            }
            for (name, field, width) in [("Host", &mut *host, 185.0), ("Port", &mut *number, 80.0)]
            {
                ui.label(name);
                changed |= ui
                    .add_enabled(disconnected, desktop::entry(field).desired_width(width))
                    .on_hover_text(if name == "Host" {
                        "Address of the other player. Use 127.0.0.1 on the same computer."
                    } else {
                        "Use the same port on all devices."
                    })
                    .changed();
                ui.end_row();
            }
        });
        if !disconnected {
            let stop = match status {
                LinkStatus::Listening { .. } => "Stop listening",
                LinkStatus::Connecting => "Cancel connection",
                LinkStatus::Room(room) if room.number() == 1 => "Close room",
                LinkStatus::Room(_) => "Leave room",
                _ => "Disconnect",
            };
            let hosting = match status {
                LinkStatus::Listening { .. } => true,
                LinkStatus::Room(room) => room.number() == 1,
                _ => false,
            };
            ui.horizontal_wrapped(|ui| {
                if ui.button(stop).clicked() {
                    self.disconnect_serial_peripheral();
                }
                if hosting {
                    address_menu(ui);
                }
            });
            return;
        }
        let number = port(number);
        let request =
            |listen| number.and_then(|port| network_link::Request::network(listen, host, port));
        let listen_request = request(true);
        let connect_request = request(false);
        if number.is_none() {
            ui.colored_label(
                ui.visuals().error_fg_color,
                "Enter a port between 1 and 65535.",
            );
        }
        if !host.trim().is_empty() && number.is_some() && connect_request.is_none() {
            ui.colored_label(
                ui.visuals().error_fg_color,
                "Enter a host name or IP address without spaces.",
            );
        }
        if changed {
            self.persist_serial_settings();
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
                .add_enabled(
                    enabled,
                    egui::Button::new(if four { "Host room" } else { "Listen" }),
                )
                .on_hover_text(if four {
                    "Host up to three other players on this port."
                } else {
                    "Wait for another player on this port."
                })
                .clicked();
            let connect = ui
                .add_enabled(
                    enabled && connect_request.is_some(),
                    egui::Button::new(if four { "Join room" } else { "Connect" }),
                )
                .on_hover_text("Join the player listening at this address.")
                .clicked();
            if let Some(request) = if listen {
                listen_request
            } else if connect {
                connect_request
            } else {
                None
            } {
                let paused = self.local_pause();
                if four {
                    self.link.start_room(request, paused);
                } else {
                    self.link.start(request, paused);
                }
            }
        });
        ui.weak("Unencrypted connection. Use a trusted network.");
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
    fn hosts_only_offer_distinct_private_ipv4_addresses() {
        let ips = [
            "127.0.0.1",
            "::1",
            "10.0.2.2",
            "192.0.2.1",
            "169.254.0.8",
            "192.168.1.80",
            "172.16.1.8",
            "10.0.2.2",
            "fd00::1",
        ];
        let list = private_addresses(ips.iter().map(|value| value.parse().unwrap()));
        assert_eq!(
            list,
            [
                Ipv4Addr::new(10, 0, 2, 2),
                Ipv4Addr::new(172, 16, 1, 8),
                Ipv4Addr::new(192, 168, 1, 80)
            ]
        );
    }

    #[test]
    fn cable_port_is_validated_before_connecting() {
        for text in ["", "0", "65536", "3.2", "host:10", "+1"] {
            assert_eq!(port(text), None);
        }
        assert_eq!(port(" 5000 "), Some(5000));
        assert_eq!(port("65535"), Some(u16::MAX));
    }
}
