//! NVIDIA cards, through the driver's own tool. `nvidia-smi` ships with every NVIDIA driver on Windows and Linux, and
//! its memory figures are device-wide: what every program together has taken, which a single process cannot see.

use std::time::Duration;

use super::command;

#[derive(Clone, Debug, PartialEq)]
pub struct SmiGpu {
    pub index: u32,
    pub name: String,
    pub driver: String,
    pub total_bytes: u64,
    pub free_bytes: u64,
}

#[derive(Clone, Debug, Default, PartialEq)]
pub struct Smi {
    pub gpus: Vec<SmiGpu>,
    /// The newest CUDA version the installed driver supports ("12.9"), from the tool's banner.
    pub cuda: Option<String>,
}

const MIB: u64 = 1 << 20;

/// `nvidia-smi --query-gpu=index,name,driver_version,memory.total,memory.free --format=csv,noheader,nounits`
pub fn parse_query(text: &str) -> Vec<SmiGpu> {
    text.lines()
        .filter_map(|line| {
            let f: Vec<&str> = line.split(',').map(str::trim).collect();
            if f.len() < 5 {
                return None;
            }
            // a card that fell off the bus answers "[N/A]" for its memory: it is listed without figures elsewhere
            Some(SmiGpu { index: f[0].parse().ok()?, name: f[1].to_string(), driver: f[2].to_string(), total_bytes: f[3].parse::<u64>().ok()? * MIB, free_bytes: f[4].parse::<u64>().ok()? * MIB })
        })
        .collect()
}

/// The CUDA version in the banner of a plain `nvidia-smi`: "CUDA Version: 12.9", or "CUDA UMD Version: 13.5" as newer
/// drivers write it.
pub fn parse_cuda_version(banner: &str) -> Option<String> {
    let rest = &banner[banner.find("CUDA")?..];
    let rest = rest.split("Version:").nth(1)?;
    let v: String = rest.trim_start().chars().take_while(|c| c.is_ascii_digit() || *c == '.').collect();
    (!v.is_empty()).then_some(v)
}

pub fn query() -> Smi {
    let timeout = Duration::from_secs(6);
    // the two calls take about 0.1 s each: side by side
    let banner = std::thread::spawn(move || command::output("nvidia-smi", &[], timeout).and_then(|b| parse_cuda_version(&b)));
    let gpus = command::output("nvidia-smi", &["--query-gpu=index,name,driver_version,memory.total,memory.free", "--format=csv,noheader,nounits"], timeout).map(|t| parse_query(&t)).unwrap_or_default();
    let cuda = banner.join().ok().flatten();
    if gpus.is_empty() {
        return Smi::default();
    }
    Smi { gpus, cuda }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn one_card() {
        let g = parse_query("0, NVIDIA GeForce RTX 5080, 621.40, 16303, 617\r\n");
        assert_eq!(g, [SmiGpu { index: 0, name: "NVIDIA GeForce RTX 5080".into(), driver: "621.40".into(), total_bytes: 16303 * MIB, free_bytes: 617 * MIB }]);
    }

    #[test]
    fn two_cards_and_a_broken_line() {
        let g = parse_query("0, NVIDIA RTX A6000, 550.54.14, 49140, 48000\n1, Tesla T4, 550.54.14, [N/A], [N/A]\nnot a line\n");
        assert_eq!(g.len(), 1);
        assert_eq!(g[0].name, "NVIDIA RTX A6000");
    }

    #[test]
    fn the_cuda_version_is_read_from_the_banner() {
        let banner = "| NVIDIA-SMI 621.40                 Driver Version: 621.40         CUDA Version: 13.1     |";
        assert_eq!(parse_cuda_version(banner).as_deref(), Some("13.1"));
        assert_eq!(parse_cuda_version("| NVIDIA-SMI 470.57   Driver Version: 470.57   CUDA Version: N/A |"), None);
        // driver 621 on Windows
        let newer = "| NVIDIA-SMI 621.40                 KMD Version: 621.40        CUDA UMD Version: 13.5     |";
        assert_eq!(parse_cuda_version(newer).as_deref(), Some("13.5"));
        assert_eq!(parse_cuda_version("no banner"), None);
    }
}
