//! Opens a cpal host without going through [`cpal::default_host`].
//!
//! `default_host` panics when the compiled-in default cannot be constructed
//! (`expect` on ALSA on Linux, WASAPI on Windows, CoreAudio on macOS).
//! [`cpal::host_from_id`] returns that failure as a `Result`. Walking
//! [`cpal::available_hosts`] keeps a missing audio stack as
//! [`AudioError::DeviceUnavailable`] instead of taking down the GUI.

use std::collections::HashMap;

use cpal::traits::{DeviceTrait, HostTrait};
use humm_core::error::AudioError;

/// The first host cpal reports as available that actually initializes.
///
/// Host order is cpal's: PipeWire, PulseAudio, JACK, then ALSA on Linux
/// when those features are compiled in (this crate uses cpal's default
/// features, so Linux is ALSA); WASAPI on Windows; CoreAudio on macOS.
pub fn system_host() -> Result<cpal::Host, AudioError> {
    let mut detail = String::from("no audio host could be initialized");
    let hosts = cpal::available_hosts();
    if hosts.is_empty() {
        return Err(AudioError::DeviceUnavailable { detail });
    }
    for id in hosts {
        match cpal::host_from_id(id) {
            Ok(host) => return Ok(host),
            Err(err) => {
                detail = format!("{id:?} host unavailable: {err}");
            }
        }
    }
    Err(AudioError::DeviceUnavailable { detail })
}

/// One enumerated input, with the id [`assign_input_ids`] will publish.
struct ListedInput {
    device: cpal::Device,
    name: String,
    stable: Option<String>,
}

/// Names of the input devices on `host`, marking the default.
///
/// The id is the display name when that name is unique. Two inputs that
/// cpal prints the same way get the name plus cpal's stable device id, so
/// each one can still be selected.
pub fn input_device_list(
    host: &cpal::Host,
) -> Result<Vec<humm_core::boundary::AudioDevice>, AudioError> {
    let listed = collect_inputs(host)?;
    let ids = assign_input_ids(
        &listed
            .iter()
            .map(|input| input.name.clone())
            .collect::<Vec<_>>(),
        &listed
            .iter()
            .map(|input| input.stable.clone())
            .collect::<Vec<_>>(),
    );
    let default_stable = host
        .default_input_device()
        .and_then(|device| device.id().ok().map(|id| id.to_string()));
    let default_name = host.default_input_device().map(|device| device.to_string());
    Ok(listed
        .into_iter()
        .zip(ids)
        .map(|(input, id)| {
            let is_default = match (&default_stable, &input.stable) {
                (Some(default), Some(stable)) => default == stable,
                _ => default_name.as_deref() == Some(input.name.as_str()),
            };
            humm_core::boundary::AudioDevice {
                id,
                name: input.name,
                is_default,
            }
        })
        .collect())
}

/// Resolves a published input id to the matching device.
///
/// `None` is the system default. A unique display name still resolves, so a
/// selection saved before a collision appeared keeps working. A shared name
/// resolves only through the disambiguated id.
pub(crate) fn resolve_input_device(
    host: &cpal::Host,
    device_id: Option<&str>,
) -> Result<cpal::Device, AudioError> {
    let Some(id) = device_id else {
        return host
            .default_input_device()
            .ok_or_else(|| AudioError::DeviceUnavailable {
                detail: "no default input device available — check the system's audio input \
                     selection"
                    .to_string(),
            });
    };
    let listed = collect_inputs(host)?;
    let ids = assign_input_ids(
        &listed
            .iter()
            .map(|input| input.name.clone())
            .collect::<Vec<_>>(),
        &listed
            .iter()
            .map(|input| input.stable.clone())
            .collect::<Vec<_>>(),
    );
    let mut name_matches = Vec::new();
    for (input, assigned) in listed.into_iter().zip(ids) {
        if assigned == id {
            return Ok(input.device);
        }
        if input.name == id {
            name_matches.push(input.device);
        }
    }
    if name_matches.len() == 1 {
        return Ok(name_matches.remove(0));
    }
    Err(AudioError::DeviceNotFound { id: id.to_string() })
}

fn collect_inputs(host: &cpal::Host) -> Result<Vec<ListedInput>, AudioError> {
    let devices = host
        .input_devices()
        .map_err(|err| AudioError::DeviceUnavailable {
            detail: format!("could not enumerate input devices: {err}"),
        })?;
    Ok(devices
        .map(|device| {
            let name = device.to_string();
            let stable = device.id().ok().map(|id| id.to_string());
            ListedInput {
                device,
                name,
                stable,
            }
        })
        .collect())
}

/// Builds one id per input. A name used once stays the id. A repeated name
/// is suffixed with the stable cpal id, or with the enumeration index when
/// cpal did not give one.
fn assign_input_ids(names: &[String], stables: &[Option<String>]) -> Vec<String> {
    let mut counts: HashMap<&str, usize> = HashMap::new();
    for name in names {
        *counts.entry(name.as_str()).or_insert(0) += 1;
    }
    names
        .iter()
        .zip(stables)
        .enumerate()
        .map(|(index, (name, stable))| {
            if counts.get(name.as_str()).copied().unwrap_or(0) <= 1 {
                return name.clone();
            }
            match stable {
                Some(stable) => format!("{name} ({stable})"),
                None => format!("{name} ({index})"),
            }
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn opening_the_system_host_returns_a_result() {
        // `Ok` when a host initializes, `Err` when it does not. Either one
        // passes, including a missing ALSA, WASAPI, or CoreAudio device.
        // No capture or playback stream is opened. A green result is not
        // device coverage.
        match system_host() {
            Ok(host) => {
                if let Ok(devices) = input_device_list(&host) {
                    let defaults = devices.iter().filter(|device| device.is_default).count();
                    assert!(defaults <= 1, "{devices:?}");
                    let mut ids = std::collections::HashSet::new();
                    for device in &devices {
                        assert!(
                            ids.insert(device.id.clone()),
                            "duplicate input id {}",
                            device.id
                        );
                    }
                }
            }
            Err(err) => {
                let detail = err.to_string();
                assert!(
                    detail.contains("audio")
                        || detail.contains("host")
                        || detail.contains("device"),
                    "{detail}"
                );
            }
        }
    }

    #[test]
    fn repeated_display_names_get_distinct_ids() {
        let names = vec![
            "Built-in".to_string(),
            "SharedMic".to_string(),
            "SharedMic".to_string(),
        ];
        let stables = vec![
            Some("alsa:builtin".to_string()),
            Some("alsa:virt_a".to_string()),
            Some("alsa:virt_b".to_string()),
        ];
        let ids = assign_input_ids(&names, &stables);
        assert_eq!(ids[0], "Built-in");
        assert_eq!(ids[1], "SharedMic (alsa:virt_a)");
        assert_eq!(ids[2], "SharedMic (alsa:virt_b)");
        assert_ne!(ids[1], ids[2]);
    }

    #[test]
    fn a_repeated_name_without_a_stable_id_uses_the_index() {
        let names = vec!["SharedMic".to_string(), "SharedMic".to_string()];
        let stables = vec![None, None];
        let ids = assign_input_ids(&names, &stables);
        assert_eq!(
            ids,
            vec!["SharedMic (0)".to_string(), "SharedMic (1)".to_string()]
        );
    }
}
