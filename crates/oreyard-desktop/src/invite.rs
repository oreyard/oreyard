//! The invite a host sends a friend: a few lines to paste into WhatsApp or Discord, with a link to
//! the website's invite page, which shows the friend how to join and what to do if it fails.
//!
//! Everything about the world is in the link's `#…` part. Browsers never send that part to any
//! server, so the address stays between the two friends.

/// The website's page for someone who was invited.
const PAGE: &str = "https://oreyard.suraniharsh.com/invite";

/// What the invite says.
pub struct Invite<'a> {
    /// The world's name, as friends see it.
    pub world: &'a str,
    /// Minecraft's version, e.g. "26.3".
    pub version: &'a str,
    /// The kind of server: "Paper", "Vanilla" or "Fabric".
    pub kind: &'a str,
    /// The address to join at.
    pub address: &'a str,
    /// The same address with its port, for launchers that can't find the port (TLauncher).
    pub with_port: Option<&'a str>,
    /// Whoever sends it: their Minecraft name.
    pub from: Option<&'a str>,
    /// Only players with a bought Minecraft account can join.
    pub bought_only: bool,
    /// The mods friends need: Fabric Loader's version and the mods' Modrinth version ids (a
    /// Fabric world's mods, and Iris for a shader). The invite page gets them for the friend,
    /// straight from Modrinth.
    pub mods: Option<(&'a str, Vec<&'a str>)>,
    /// The world's shader: its Modrinth version id.
    pub shader: Option<&'a str>,
}

impl Invite<'_> {
    /// The link to the invite page.
    pub fn link(&self) -> String {
        let kind = self.kind.to_lowercase();
        let mut values = vec![
            ("address", self.address),
            ("world", self.world),
            ("version", self.version),
            ("type", &kind),
        ];
        if let Some(with_port) = self.with_port.filter(|long| *long != self.address) {
            values.push(("port", with_port));
        }
        if let Some(from) = self.from {
            values.push(("from", from));
        }
        values.push(("account", if self.bought_only { "bought" } else { "any" }));
        let mut values: Vec<String> = values
            .into_iter()
            .map(|(key, value)| format!("{key}={}", encode(value)))
            .collect();
        if let Some((loader, mods)) = &self.mods {
            values.push(format!("loader={}", encode(loader)));
            // Modrinth's ids are letters and digits, so a dot can't be part of one.
            let ids: Vec<String> = mods.iter().map(|id| encode(id)).collect();
            values.push(format!("mods={}", ids.join(".")));
        }
        if let Some(shader) = self.shader {
            values.push(format!("shader={}", encode(shader)));
        }
        format!("{PAGE}#{}", values.join("&"))
    }

    /// The message to paste: who, what, where, and the link for help.
    pub fn message(&self) -> String {
        let mut server = format!("{} server", self.kind);
        // A Vanilla or Paper world's mods are only the shader's: it says shader alone.
        match &self.mods {
            Some((_, mods)) if self.kind != "Fabric" || mods.is_empty() => {}
            Some((_, mods)) if mods.len() == 1 => server.push_str(", 1 mod"),
            Some((_, mods)) => server.push_str(&format!(", {} mods", mods.len())),
            None => {}
        }
        if self.shader.is_some() {
            server.push_str(", a shader");
        }
        format!(
            "Come play Minecraft with me on {world}!\n\
             Address: {address}\n\
             Version: Java Edition {version} ({server})\n\
             How to join: {link}",
            world = self.world,
            address = self.address,
            version = self.version,
            link = self.link(),
        )
    }
}

/// Makes text safe inside a link: letters, digits and `-._~` stay, the rest becomes `%XX`.
fn encode(text: &str) -> String {
    let mut safe = String::with_capacity(text.len());
    for byte in text.bytes() {
        match byte {
            b'A'..=b'Z' | b'a'..=b'z' | b'0'..=b'9' | b'-' | b'.' | b'_' | b'~' => {
                safe.push(byte as char)
            }
            _ => safe.push_str(&format!("%{byte:02X}")),
        }
    }
    safe
}

#[cfg(test)]
mod tests {
    use super::*;

    fn sunny() -> Invite<'static> {
        Invite {
            world: "Sunny Hills",
            version: "26.3",
            kind: "Paper",
            address: "lr-struggle.tun.ply.gg",
            with_port: Some("lr-struggle.tun.ply.gg:41234"),
            from: Some("Surani"),
            bought_only: false,
            mods: None,
            shader: None,
        }
    }

    #[test]
    fn a_shader_goes_along_with_iris() {
        let invite = Invite {
            kind: "Vanilla",
            with_port: None,
            mods: Some(("0.20.1", vec!["YL57xq9U", "AANobbMI"])),
            shader: Some("fokAwHpM"),
            ..sunny()
        };
        assert!(
            invite
                .link()
                .ends_with("&loader=0.20.1&mods=YL57xq9U.AANobbMI&shader=fokAwHpM")
        );
        assert!(
            invite
                .message()
                .contains("Version: Java Edition 26.3 (Vanilla server, a shader)")
        );
        let modded = Invite {
            kind: "Fabric",
            ..invite
        };
        assert!(
            modded
                .message()
                .contains("(Fabric server, 2 mods, a shader)")
        );
    }

    #[test]
    fn a_modded_world_sends_its_mods_along() {
        let invite = Invite {
            kind: "Fabric",
            with_port: None,
            mods: Some(("0.20.1", vec!["uim1dISX", "W9og9eYF"])),
            ..sunny()
        };
        assert!(
            invite
                .link()
                .ends_with("&account=any&loader=0.20.1&mods=uim1dISX.W9og9eYF")
        );
        assert!(
            invite
                .message()
                .contains("Version: Java Edition 26.3 (Fabric server, 2 mods)")
        );
    }

    #[test]
    fn the_link_carries_everything_after_the_hash() {
        assert_eq!(
            sunny().link(),
            "https://oreyard.suraniharsh.com/invite#address=lr-struggle.tun.ply.gg\
             &world=Sunny%20Hills&version=26.3&type=paper&port=lr-struggle.tun.ply.gg%3A41234\
             &from=Surani&account=any"
        );
    }

    #[test]
    fn odd_names_cant_break_the_link() {
        let invite = Invite {
            world: "Riya & Max's #1 world",
            from: None,
            with_port: None,
            bought_only: true,
            ..sunny()
        };
        assert_eq!(
            invite.link(),
            "https://oreyard.suraniharsh.com/invite#address=lr-struggle.tun.ply.gg\
             &world=Riya%20%26%20Max%27s%20%231%20world&version=26.3&type=paper&account=bought"
        );
        // Letters outside English are sent as UTF-8, which the page reads back.
        assert_eq!(
            encode("दोस्त"),
            "%E0%A4%A6%E0%A5%8B%E0%A4%B8%E0%A5%8D%E0%A4%A4"
        );
    }

    #[test]
    fn a_wifi_address_with_its_port_isnt_sent_twice() {
        let invite = Invite {
            address: "192.168.1.20:25566",
            with_port: Some("192.168.1.20:25566"),
            ..sunny()
        };
        assert!(!invite.link().contains("port="));
    }

    #[test]
    fn the_message_says_where_and_which_version() {
        let message = sunny().message();
        let lines: Vec<&str> = message.lines().collect();
        assert_eq!(lines[0], "Come play Minecraft with me on Sunny Hills!");
        assert_eq!(lines[1], "Address: lr-struggle.tun.ply.gg");
        assert_eq!(lines[2], "Version: Java Edition 26.3 (Paper server)");
        assert!(lines[3].starts_with("How to join: https://oreyard.suraniharsh.com/invite#"));
        assert_eq!(lines.len(), 4);
    }
}
