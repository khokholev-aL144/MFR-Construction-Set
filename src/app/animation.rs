//! Animation sampling for the render window and actor preview.
use glam::{EulerRot, Mat3, Quat, Vec3};
use std::collections::HashMap;
use tes3::nif::*;

use super::assets::Assets;

fn sample<K, V: Copy>(
    keys: &[K], time: f32, get: impl Fn(&K) -> (f32, V), blend: impl Fn(V, V, f32) -> V,
) -> Option<V> {
    let i = keys.partition_point(|k| get(k).0 <= time);
    let Some(lo) = i.checked_sub(1).and_then(|i| keys.get(i)) else {
        return keys.first().map(|key| get(key).1);
    };
    let (start, a) = get(lo);
    match keys.get(i).map(get) {
        Some((stop, b)) if stop > start => Some(blend(a, b, ((time - start) / (stop - start)).clamp(0.0, 1.0))),
        _ => Some(a),
    }
}

fn scalar(data: &NiFloatData, time: f32) -> Option<f32> {
    let lerp = |a, b, t| a + (b - a) * t;
    match &data.keys {
        NiFloatKey::LinKey(k) => sample(k, time, |k| (k.time, k.value), lerp),
        NiFloatKey::BezKey(k) => sample(k, time, |k| (k.time, k.value), lerp),
        NiFloatKey::TCBKey(k) => sample(k, time, |k| (k.time, k.value), lerp),
    }
}

#[derive(Default)]
struct Pose {
    rotation: Option<Mat3>,
    translation: Option<Vec3>,
    scale: Option<f32>,
}

fn pose(data: &NiKeyframeData, time: f32) -> Pose {
    let rotate = |a: Quat, b: Quat, t| a.normalize().slerp(b.normalize(), t);
    let q = match &data.rotations.keys {
        NiRotKey::LinKey(k) => sample(k, time, |k| (k.time, k.value), rotate),
        NiRotKey::BezKey(k) => sample(k, time, |k| (k.time, k.value), rotate),
        NiRotKey::TCBKey(k) => sample(k, time, |k| (k.time, k.value), rotate),
        NiRotKey::EulerKey(k) => {
            let angles = k.axes.each_ref().map(|axis| scalar(axis, time).unwrap_or(0.0));
            // Morrowind's embedded XYZ rotation controllers.
            Some(Quat::from_euler(EulerRot::XYZ, angles[0], angles[1], angles[2]))
        }
    };
    let pos = match &data.translations.keys {
        NiPosKey::LinKey(k) => sample(k, time, |k| (k.time, k.value), Vec3::lerp),
        NiPosKey::BezKey(k) => sample(k, time, |k| (k.time, k.value), Vec3::lerp),
        NiPosKey::TCBKey(k) => sample(k, time, |k| (k.time, k.value), Vec3::lerp),
    };
    Pose {
        rotation: q.filter(|q| q.is_finite() && q.length_squared() > 0.001).map(|q| Mat3::from_quat(q.normalize()).transpose()),
        translation: pos.filter(|p| p.is_finite()),
        scale: scalar(&data.scales, time).filter(|v| v.is_finite() && *v > 0.0),
    }
}

fn apply(node: &mut NiAVObject, pose: Pose) {
    if let Some(v) = pose.rotation { node.rotation = v; }
    if let Some(v) = pose.translation { node.translation = v; }
    if let Some(v) = pose.scale { node.scale = v; }
}

fn time_in(start: f32, end: f32, offset: f32) -> f32 {
    if !start.is_finite() || !end.is_finite() { return offset; }
    let duration = end - start;
    start + if duration.is_finite() && duration > 0.0 { offset.rem_euclid(duration) } else { 0.0 }
}

fn control_time(c: &NiTimeController, offset: f32) -> f32 {
    let offset = offset * c.frequency + c.phase;
    time_in(c.start_time, c.stop_time, if offset.is_finite() { offset } else { 0.0 })
}

fn kf_pose(stream: &NiStream, offset: f32, absolute: Option<f32>) -> HashMap<String, Pose> {
    let mut poses = HashMap::new();
    for helper in stream.objects_of_type::<NiSequenceStreamHelper>() {
        let Some(keys) = stream.get_as::<_, NiTextKeyExtraData>(helper.extra_data) else { continue };
        let group = |name: &str, event: &str| {
            let line = format!("{name}: {event}");
            keys.keys.iter().find(|key| key.value.lines().any(|s| s.trim().eq_ignore_ascii_case(&line))).map(|k| k.time)
        };
        let clip = ["idle", "idle1", "idle2", "idle3"].into_iter()
            .find_map(|name| Some((group(name, "start")?, group(name, "stop")?)));
        let Some(time) = absolute.or_else(|| clip.map(|(start, stop)| time_in(start, stop, offset))) else { continue };
        let (mut extra, mut ctrl) = (keys.next, helper.controller);
        for _ in 0..4096 {
            let Some(bone) = stream.get_as::<_, NiStringExtraData>(extra) else { break };
            let Some(key) = stream.get_as::<_, NiKeyframeController>(ctrl) else { break };
            if let Some(data) = stream.get(key.data) {
                poses.insert(bone.value.to_ascii_lowercase(), pose(data, time));
            }
            (extra, ctrl) = (bone.next, key.next);
        }
    }
    poses
}

pub(super) fn companion(assets: &mut Assets, model: &str) -> Option<Vec<u8>> {
    let model = model.replace('/', "\\");
    let (path, filename) = model.rsplit_once('\\').map_or(("", model.as_str()), |(p, f)| (p, f));
    let stem = filename.rsplit_once('.').map_or(filename, |(f, _)| f);
    let prefixed = if stem.starts_with(['x', 'X']) { stem.to_string() } else { format!("x{stem}") };
    let relative = |name: &str| {
        if path.is_empty() { format!("{name}.kf") } else { format!("{path}\\{name}.kf") }
    };
    assets.read("Meshes", &relative(&prefixed)).or_else(|| {
        (prefixed != stem).then(|| assets.read("Meshes", &relative(stem))).flatten()
    })
}

fn frame_in(bytes: &[u8], kf: Option<&[u8]>, frame: u32) -> Option<Vec<u8>> {
    let offset = frame as f32 / 30.0;
    let scene = load_stream(bytes)?;
    let kf = kf.and_then(load_stream);
    apply_frame(scene, kf.as_ref(), offset, None)
}

fn load_stream(bytes: &[u8]) -> Option<NiStream> {
    let mut stream = NiStream::new();
    stream.load_bytes(bytes).ok()?;
    Some(stream)
}

fn apply_frame(mut scene: NiStream, kf: Option<&NiStream>, offset: f32, absolute: Option<f32>) -> Option<Vec<u8>> {
    let mut poses = kf.map_or_else(HashMap::new, |kf| kf_pose(kf, offset, absolute));
    let controller_time = |c: &NiTimeController| absolute.map_or_else(|| control_time(c, offset), |time| {
        if c.start_time.is_finite() && c.stop_time.is_finite() && c.start_time <= c.stop_time {
            time.clamp(c.start_time, c.stop_time)
        } else { time }
    });
    let mut changed = false;
    for node in scene.objects_of_type_mut::<NiAVObject>() {
        let name = node.name.to_ascii_lowercase();
        if let Some(mut pose) = poses.remove(&name) {
            if matches!(name.as_str(), "root bone" | "bip01") {
                // World placement and skeleton orientation belong to the reference, not to the clip.
                continue;
            }
            if absolute.is_none() { pose.translation = None; }
            apply(node, pose);
            changed = true;
        }
    }

    // Inline tracks have explicit links. Resolve them before borrowing the scene mutably.
    let transforms: Vec<_> = scene.objects_of_type::<NiKeyframeController>().filter_map(|c| {
        scene.get_as::<_, NiAVObject>(c.target)?;
        if kf.is_some() { return None; }
        let data = scene.get(c.data)?;
        Some((c.target.cast::<NiAVObject>(), pose(data, controller_time(c))))
    }).collect();
    for (link, pose) in transforms {
        if let Some(node) = scene.get_mut(link) { apply(node, pose); changed = true; }
    }

    let flips: Vec<_> = scene.objects_of_type::<NiFlipController>().filter_map(|c| {
        if c.textures.is_empty() || !c.secs_per_frame.is_finite() || c.secs_per_frame <= 0.0 { return None; }
        let index = ((controller_time(c) - c.flip_start_time) / c.secs_per_frame).floor().max(0.0) as usize;
        Some((c.target.cast::<NiTexturingProperty>(), c.affected_map as usize, c.textures[index % c.textures.len()]))
    }).collect();
    for (link, slot, texture) in flips {
        let Some(property) = scene.get_mut(link) else { continue };
        if let Some(Some(TextureMap::Map(map))) = property.texture_maps.get_mut(slot) {
            map.texture = texture;
            changed = true;
        }
    }

    let uvs: Vec<_> = scene.objects_of_type::<NiUVController>().filter_map(|c| {
        let mesh = scene.get_as::<_, NiGeometry>(c.target)?;
        let uv = scene.get(c.data)?;
        let t = controller_time(c);
        let get = |d, fallback| scalar(d, t).unwrap_or(fallback);
        Some((mesh.geometry_data, c.texture_set as usize, [
            get(&uv.u_offset_data, 0.0), get(&uv.v_offset_data, 0.0),
            get(&uv.u_tiling_data, 1.0), get(&uv.v_tiling_data, 1.0),
        ]))
    }).collect();
    for (link, index, [x, y, scale_x, scale_y]) in uvs {
        let Some(geom) = scene.get_mut(link) else { continue };
        let count = geom.vertices.len();
        let start = count.saturating_mul(index);
        if let Some(slice) = geom.uv_sets.get_mut(start..start.saturating_add(count)) {
            for uv in slice {
                uv.x = (uv.x - 0.5) * scale_x + 0.5 - x;
                uv.y = (uv.y - 0.5) * scale_y + 0.5 - y;
            }
            changed = true;
        }
    }
    changed.then(|| scene.save_bytes().ok()).flatten()
}

pub(super) fn frame(bytes: &[u8], kf: Option<&[u8]>, frame: u32) -> Option<Vec<u8>> {
    // The ordinary geometry loader remains the fallback for unusual or incomplete NIFs.
    if kf.is_none() && ![b"NiKeyframeController".as_slice(), b"NiFlipController", b"NiUVController"]
        .iter().any(|tag| bytes.windows(tag.len()).any(|s| s == *tag))
    {
        return None;
    }
    super::ui::QUIET_PANIC.with(|quiet| {
        let previous = quiet.replace(true);
        let result = std::panic::catch_unwind(|| frame_in(bytes, kf, frame)).ok().flatten();
        quiet.set(previous);
        result
    })
}

#[derive(Clone, Debug)]
pub(super) struct AnimationGroup {
    pub name: String,
    pub start: f32,
    pub stop: f32,
}

fn animation_groups(stream: &NiStream) -> Vec<AnimationGroup> {
    let mut events: Vec<(f32, &str)> = stream.objects_of_type::<NiTextKeyExtraData>()
        .flat_map(|text| &text.keys)
        .filter(|key| key.time.is_finite())
        .flat_map(|key| key.value.lines().map(|line| (key.time, line)))
        .collect();
    events.sort_by(|a, b| a.0.total_cmp(&b.0));
    let mut starts = HashMap::new();
    let mut groups = Vec::new();
    for (time, line) in events {
        let Some((name, action)) = line.trim().split_once(':') else { continue };
        let name = name.trim();
        if name.is_empty() { continue; }
        let key = name.to_ascii_lowercase();
        match action.trim().to_ascii_lowercase().as_str() {
            "start" => { starts.insert(key, time); }
            "stop" => {
                if let Some(start) = starts.remove(&key).filter(|start| *start < time) {
                    if !groups.iter().any(|group: &AnimationGroup| group.name.eq_ignore_ascii_case(name)) {
                        groups.push(AnimationGroup { name: name.to_owned(), start, stop: time });
                    }
                }
            }
            _ => {}
        }
    }
    groups.sort_by_key(|group| group.name.to_ascii_lowercase());
    groups
}

pub(super) struct PreviewAnimation {
    scene: NiStream,
    kf: Option<NiStream>,
    pub groups: Vec<AnimationGroup>,
}

impl PreviewAnimation {
    pub fn load(bytes: &[u8], kf: Option<&[u8]>) -> Option<Self> {
        super::nifview::guard(|| -> Result<_, String> {
            let Some(scene) = load_stream(bytes) else { return Ok(None) };
            let kf = kf.and_then(load_stream);
            let mut groups = kf.as_ref().map(animation_groups).unwrap_or_default();
            if groups.is_empty() { groups = animation_groups(&scene); }
            if groups.is_empty() {
                let mut tracks = scene.objects_of_type::<NiTimeController>()
                    .filter(|c| c.start_time.is_finite() && c.stop_time.is_finite() && c.start_time < c.stop_time);
                if let Some(first) = tracks.next() {
                    let (start, stop) = tracks.fold((first.start_time, first.stop_time), |(a, b), c| {
                        (a.min(c.start_time), b.max(c.stop_time))
                    });
                    groups.push(AnimationGroup { name: "Animation".into(), start, stop });
                }
            }
            Ok(Some(Self { scene, kf, groups }))
        }).ok().flatten()
    }

    pub fn sample(&self, group: usize, offset: f32) -> Option<Vec<u8>> {
        let group = self.groups.get(group)?;
        let time = (group.start + offset).clamp(group.start, group.stop);
        super::nifview::guard(|| Ok(apply_frame(self.scene.clone(), self.kf.as_ref(), offset, Some(time)))).ok().flatten()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    #[ignore = "requires the local Morrowind Data Files"]
    fn real_actor_and_sprite_frames() {
        let data = std::path::PathBuf::from(std::env::var_os("MFRCS_TEST_MESHES").unwrap());
        let load = |path| std::fs::read(data.join(path)).unwrap();
        let npc = load("base_anim.nif");
        let npc_kf = load("xbase_anim.kf");
        let first = frame(&npc, Some(&npc_kf), 0).expect("NPC animation");
        let later = frame(&npc, Some(&npc_kf), 12).expect("NPC next frame");
        assert_ne!(first, later);
        assert!(!super::super::nifview::skeleton(&later).unwrap().is_empty());

        let kf = load(r"r\xshalk.kf");
        let creature = load(r"r\xshalk.nif");
        let a = frame(&creature, Some(&kf), 0).expect("shalk animation");
        let b = frame(&creature, Some(&kf), 9).expect("shalk next frame");
        let va: Vec<_> = super::super::nifview::extract(&a, false).unwrap().into_iter().map(|p| p.v).collect();
        let vb: Vec<_> = super::super::nifview::extract(&b, false).unwrap().into_iter().map(|p| p.v).collect();
        assert!(!va.is_empty());
        assert_eq!(va.len(), vb.len());
        assert!(va.iter().flatten().flatten().all(|x| x.is_finite()));
        // Shalk's neutral idle can be held for the entire clip.

        let sprite = load(r"sky\x\sky_ex_nord_we_04_03.nif");
        let base = frame(&sprite, None, 0).expect("sprite animation");
        let texture_ids = |bytes: &[u8]| {
            let mut s = NiStream::new();
            s.load_bytes(bytes).unwrap();
            s.objects_of_type::<NiTexturingProperty>().flat_map(|p| {
                p.texture_maps.iter().filter_map(|slot| match slot {
                    Some(TextureMap::Map(map)) => match &s.get(map.texture)?.source {
                        TextureSource::External(path) => Some(path.clone()),
                        _ => None,
                    },
                    _ => None,
                })
            }).collect::<Vec<_>>()
        };
        assert!((1..60).any(|n| frame(&sprite, None, n).is_some_and(|b| texture_ids(&base) != texture_ids(&b))));
    }
}
