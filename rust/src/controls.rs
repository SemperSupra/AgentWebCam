use super::*;
use cameras::controls::{ControlRange, Controls};
use rmcp::schemars;

#[derive(Clone, Debug, Default, serde::Deserialize, schemars::JsonSchema)]
pub struct ControlPatch {
    pub focus: Option<f32>,
    pub auto_focus: Option<bool>,
    pub exposure: Option<f32>,
    pub auto_exposure: Option<bool>,
    pub white_balance_temperature: Option<f32>,
    pub auto_white_balance: Option<bool>,
    pub brightness: Option<f32>,
    pub contrast: Option<f32>,
    pub saturation: Option<f32>,
    pub sharpness: Option<f32>,
    pub gain: Option<f32>,
    pub backlight_compensation: Option<f32>,
    pub pan: Option<f32>,
    pub tilt: Option<f32>,
    pub zoom: Option<f32>,
}

pub fn validate_range(val: Option<f32>, range: Option<&ControlRange>) -> Result<()> {
    let Some(v) = val else { return Ok(()) };
    if !v.is_finite() {
        return Err("invalid_control_value");
    }
    let Some(r) = range else {
        return Err("control_unsupported");
    };
    if v < r.min || v > r.max {
        return Err("control_out_of_range");
    }
    Ok(())
}

pub fn validate_bool(val: Option<bool>, supported: Option<bool>) -> Result<()> {
    if val.is_some() && supported != Some(true) {
        return Err("control_unsupported");
    }
    Ok(())
}

pub fn validate_patch(patch: &ControlPatch, caps: &cameras::controls::ControlCapabilities) -> Result<()> {
    validate_range(patch.focus, caps.focus.as_ref())?;
    validate_bool(patch.auto_focus, caps.auto_focus)?;
    validate_range(patch.exposure, caps.exposure.as_ref())?;
    validate_bool(patch.auto_exposure, caps.auto_exposure)?;
    validate_range(
        patch.white_balance_temperature,
        caps.white_balance_temperature.as_ref(),
    )?;
    validate_bool(patch.auto_white_balance, caps.auto_white_balance)?;
    validate_range(patch.brightness, caps.brightness.as_ref())?;
    validate_range(patch.contrast, caps.contrast.as_ref())?;
    validate_range(patch.saturation, caps.saturation.as_ref())?;
    validate_range(patch.sharpness, caps.sharpness.as_ref())?;
    validate_range(patch.gain, caps.gain.as_ref())?;
    validate_range(
        patch.backlight_compensation,
        caps.backlight_compensation.as_ref(),
    )?;
    validate_range(patch.pan, caps.pan.as_ref())?;
    validate_range(patch.tilt, caps.tilt.as_ref())?;
    validate_range(patch.zoom, caps.zoom.as_ref())?;
    Ok(())
}

fn to_controls(patch: &ControlPatch) -> Controls {
    Controls {
        focus: patch.focus,
        auto_focus: patch.auto_focus,
        exposure: patch.exposure,
        auto_exposure: patch.auto_exposure,
        white_balance_temperature: patch.white_balance_temperature,
        auto_white_balance: patch.auto_white_balance,
        brightness: patch.brightness,
        contrast: patch.contrast,
        saturation: patch.saturation,
        sharpness: patch.sharpness,
        gain: patch.gain,
        backlight_compensation: patch.backlight_compensation,
        power_line_frequency: None,
        pan: patch.pan,
        tilt: patch.tilt,
        zoom: patch.zoom,
    }
}

fn snapshot_json(c: &Controls) -> Value {
    json!({
        "focus": c.focus,
        "auto_focus": c.auto_focus,
        "exposure": c.exposure,
        "auto_exposure": c.auto_exposure,
        "white_balance_temperature": c.white_balance_temperature,
        "auto_white_balance": c.auto_white_balance,
        "brightness": c.brightness,
        "contrast": c.contrast,
        "saturation": c.saturation,
        "sharpness": c.sharpness,
        "gain": c.gain,
        "backlight_compensation": c.backlight_compensation,
        "power_line_frequency": c.power_line_frequency.map(|p| format!("{p:?}")),
        "pan": c.pan,
        "tilt": c.tilt,
        "zoom": c.zoom,
    })
}

pub fn read(id: &str) -> Result<Value> {
    if id.trim().is_empty() {
        return Err("invalid_id");
    }
    let d = unique(devices()?.into_iter().filter(|d| d.id.0 == id))?;
    let current = cameras::controls::read_controls(&d).map_err(backend)?;
    Ok(json!({
        "id": d.id.0,
        "name": d.name,
        "controls": snapshot_json(&current),
    }))
}

pub fn set(id: &str, patch: &ControlPatch, origin: &str) -> Result<Value> {
    if id.trim().is_empty() {
        return Err("invalid_id");
    }
    let d = unique(devices()?.into_iter().filter(|d| d.id.0 == id))?;
    let caps = cameras::controls::control_capabilities(&d).map_err(backend)?;
    validate_patch(patch, &caps)?;
    let _lease = session::Lease::request(id, origin, "Adjust camera hardware controls")?;
    let d = unique(devices()?.into_iter().filter(|d| d.id.0 == id))?;
    cameras::controls::apply_controls(&d, &to_controls(patch)).map_err(backend)?;
    let after = cameras::controls::read_controls(&d).map_err(backend)?;
    let snap = snapshot_json(&after);
    events::emit("controls_applied", json!({"camera": d.name}));
    Ok(json!({
        "id": d.id.0,
        "name": d.name,
        "controls": snap,
    }))
}

pub fn reset(id: &str, origin: &str) -> Result<Value> {
    if id.trim().is_empty() {
        return Err("invalid_id");
    }
    let _d = unique(devices()?.into_iter().filter(|d| d.id.0 == id))?;
    let _lease = session::Lease::request(id, origin, "Reset camera controls to defaults")?;
    let d = unique(devices()?.into_iter().filter(|d| d.id.0 == id))?;
    cameras::controls::reset_to_defaults(&d).map_err(backend)?;
    let after = cameras::controls::read_controls(&d).map_err(backend)?;
    let snap = snapshot_json(&after);
    events::emit("controls_reset", json!({"camera": d.name}));
    Ok(json!({
        "id": d.id.0,
        "name": d.name,
        "controls": snap,
    }))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn validate_range_and_bool_fail_closed() {
        let mut caps = cameras::controls::ControlCapabilities::default();
        assert_eq!(validate_bool(Some(true), caps.auto_focus), Err("control_unsupported"));
        assert_eq!(validate_range(Some(10.0), caps.pan.as_ref()), Err("control_unsupported"));
        caps.auto_focus = Some(true);
        assert!(validate_bool(Some(true), caps.auto_focus).is_ok());
        assert_eq!(
            validate_range(Some(f32::NAN), caps.pan.as_ref()),
            Err("invalid_control_value")
        );
    }
}
