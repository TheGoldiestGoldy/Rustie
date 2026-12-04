// SPDX-License-Identifier: GPL-3.0-or-later
//! Saved-project compatibility (maturity 5). Every fixture under
//! `tests/fixtures/projects/` must open, save and reopen identically, and the
//! current model must serialize exactly the keys recorded for the current
//! schema version. Renaming or removing a field fails here until a
//! migration step and a new fixture are added (see docs/PROJECT_FORMAT.md).
use daw_core::drum_rack::{DrumRackState, SampleRef};
use daw_core::groove::{ClipGroove, GrooveTemplate};
use daw_core::plugin_state::PluginStateBlob;
use daw_core::sampler::SamplerState;
use daw_core::{
    ArrangementLoop, AudioClip, AutomationLane, AutomationTarget, BuiltinEffect, BuiltinEffectKind,
    BuiltinInstrument, CURRENT_SCHEMA_VERSION, ClapLiveInsert, Clip, ClipKind, ControllerLane,
    ControllerPoint, ControllerTarget, MidiClip, MidiNote, MusicalTime, PitchClass, Project,
    RecordInputChannels, ScaleDefinition, ScaleMode, SidechainConfig, Tempo, Track, TrackKind,
    TrackSend, load_project_bytes, project_to_json,
};
use std::collections::BTreeSet;
use std::path::{Path, PathBuf};

fn fixtures() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/fixtures/projects")
}

fn ticks(t: i64) -> MusicalTime {
    MusicalTime::from_ticks(t)
}

/// A project that uses every saved field, so its JSON lists every key.
fn full_project() -> Project {
    let mut project = Project::new("Fixture Song", Tempo::from_bpm(97.0).unwrap());
    project
        .tempo_map
        .insert(ticks(960 * 16), Tempo::from_bpm(120.0).unwrap())
        .unwrap();
    project.global_scale = Some(ScaleDefinition::new(
        PitchClass::new(9).unwrap(),
        ScaleMode::NaturalMinor,
    ));
    project.metronome_enabled = true;
    project.metronome_volume = 0.6;
    project.session = Some(Default::default());
    project.arrangement_loop = Some(ArrangementLoop {
        start: ticks(0),
        end: ticks(960 * 8),
        enabled: true,
    });
    project.groove.swing_percent = 60.0;

    let mut group = Track::new(1, "Drums bus", TrackKind::Group);
    group
        .effects
        .push(BuiltinEffect::new(BuiltinEffectKind::Eq3));
    group.sends.push(TrackSend::post_fader(7, 0.25));

    let mut drums = Track::new(2, "Drums", TrackKind::Midi);
    drums.group_id = Some(1);
    drums.muted = true;
    let mut rack = DrumRackState {
        kit: Some("Boom".into()),
        ..Default::default()
    };
    rack.pads[0].sample = Some(SampleRef::Factory {
        kit: "Boom".into(),
        voice: "Kick".into(),
    });
    rack.pads[1].sample = Some(SampleRef::File {
        path: PathBuf::from("samples/snare.wav"),
    });
    rack.pads[2].choke = Some(1);
    rack.pads[2].muted = true;
    drums.instrument = Some(BuiltinInstrument {
        drum_rack: Some(rack),
        ..BuiltinInstrument::new(daw_core::DRUM_RACK_BANK, "Boom")
    });
    let mut notes = MidiClip::new(vec![MidiNote {
        pitch: 36,
        start: ticks(0),
        duration: ticks(240),
        velocity: 110,
        muted: false,
    }]);
    let mut bend = ControllerLane::new(ControllerTarget::PitchBend);
    bend.points.push(ControllerPoint {
        time: ticks(0),
        value: 0.5,
        step: true,
    });
    notes.controllers.push(bend);
    notes
        .controllers
        .push(ControllerLane::new(ControllerTarget::Cc(1)));
    drums.clips.push(Clip {
        id: 20,
        start: ticks(0),
        duration: ticks(960 * 4),
        kind: ClipKind::Midi(notes.clone()),
        scale_override: Some(ScaleDefinition::new(
            PitchClass::new(0).unwrap(),
            ScaleMode::Major,
        )),
        groove: Some(ClipGroove::new(GrooveTemplate::Swing16, 70.0, 7)),
    });
    drums.session_slots.insert(
        1,
        Clip {
            id: 21,
            start: ticks(0),
            duration: ticks(960 * 4),
            kind: ClipKind::Midi(notes),
            scale_override: None,
            groove: None,
        },
    );
    drums.pitch_bend_range = 12;
    drums.armed = true;

    let mut keys = Track::new(3, "Keys", TrackKind::Midi);
    keys.instrument = Some(BuiltinInstrument {
        sampler: Some(SamplerState {
            sample: Some(SampleRef::File {
                path: PathBuf::from("samples/pad.wav"),
            }),
            ..serde_json::from_str("{}").unwrap()
        }),
        ..BuiltinInstrument::new(daw_core::SAMPLER_BANK, "Pad")
    });
    let mut lnf = Track::new(4, "Piano", TrackKind::Midi);
    lnf.instrument = Some(BuiltinInstrument::lnf1([0.5; 20]));
    let mut synth = Track::new(5, "Synth", TrackKind::Midi);
    synth.instrument = Some(BuiltinInstrument {
        native_params: Some(vec![0.25; 8]),
        ..BuiltinInstrument::new(daw_core::SYN1_BANK, "Init")
    });
    synth.live_inserts.push(ClapLiveInsert {
        uid: 7001,
        bundle: PathBuf::from("/usr/lib/clap/Surge XT.clap"),
        class_id: "org.surge-synth-team.surge-xt".into(),
        enabled: false,
        state: Some(
            PluginStateBlob::from_bytes("clap", "org.surge-synth-team.surge-xt", 48_000, b"state")
                .unwrap(),
        ),
        last_touched: Some(42),
    });
    let mut cutoff = AutomationLane::new(AutomationTarget::PluginParam {
        insert_uid: 7001,
        param_id: 42,
    });
    cutoff.set_point(ticks(0), 0.2);
    cutoff.set_point(ticks(960 * 4), 0.9);
    synth.automation.push(cutoff);

    let mut vocal = Track::new(6, "Vocal", TrackKind::Audio);
    vocal.solo = true;
    vocal.volume = 0.8;
    vocal.pan = -0.25;
    vocal.record_input = Some("AIR 192|6".into());
    vocal.record_input_id = Some("alsa_input.usb-AIR".into());
    vocal.record_input_channels = RecordInputChannels::Mono2;
    let mut comp = BuiltinEffect::new(BuiltinEffectKind::Compressor);
    comp.sidechain = Some(SidechainConfig {
        source_track: 2,
        hpf_hz: 80.0,
        listen: true,
        key_gain_db: 3.0,
    });
    vocal.effects.push(comp);
    vocal
        .effects
        .push(BuiltinEffect::new(BuiltinEffectKind::VocalReverb));
    let mut automation = AutomationLane::new(AutomationTarget::Volume);
    automation.set_point(ticks(0), 0.5);
    automation.set_point(ticks(960), 1.0);
    vocal.automation.push(automation);
    vocal
        .automation
        .push(AutomationLane::new(AutomationTarget::Pan));
    vocal.clips.push(Clip {
        id: 60,
        start: ticks(960),
        duration: ticks(960 * 2),
        kind: ClipKind::Audio(AudioClip {
            source: PathBuf::from("Recordings/take-1.wav"),
            warped: false,
            source_offset_frames: 4410,
            gain: 0.9,
            fade_in_ms: 10,
            fade_out_ms: 25,
            reversed: false,
            pitch_semitones: 0.0,
            fine_cents: 0.0,
        }),
        scale_override: None,
        groove: None,
    });
    let mut return_track = Track::new(7, "A Return", TrackKind::Return);
    let mut reverb = BuiltinEffect::new(BuiltinEffectKind::VocalReverb);
    reverb.wet = 1.0;
    return_track.effects.push(reverb);
    // Returns take plug-ins too, and their parameters automate the same way.
    return_track.live_inserts.push(ClapLiveInsert {
        uid: 7101,
        bundle: PathBuf::from("/usr/lib/clap/Dragonfly Room Reverb.clap"),
        class_id: "michaelwillis.dragonfly-room-reverb".into(),
        enabled: true,
        state: None,
        last_touched: Some(3),
    });
    let mut decay = AutomationLane::new(AutomationTarget::PluginParam {
        insert_uid: 7101,
        param_id: 3,
    });
    decay.set_point(ticks(0), 0.4);
    return_track.automation.push(decay);
    vocal.sends.push(TrackSend::post_fader(7, 0.5));
    project.master.volume = 0.9;
    project
        .master
        .effects
        .push(BuiltinEffect::new(BuiltinEffectKind::Limiter));
    project.tracks = vec![group, drums, keys, lnf, synth, vocal, return_track];
    // Effect ids are random per session; the fixture needs fixed ones.
    for (n, effect) in project
        .tracks
        .iter_mut()
        .flat_map(|track| &mut track.effects)
        .chain(&mut project.master.effects)
        .enumerate()
    {
        effect.uid = 101 + n as u64;
    }
    project
}

/// Every key path in a JSON document, array indices collapsed to `[]`.
fn key_paths(value: &serde_json::Value, prefix: &str, out: &mut BTreeSet<String>) {
    match value {
        serde_json::Value::Object(map) => {
            for (key, child) in map {
                let path = format!("{prefix}.{key}");
                out.insert(path.clone());
                key_paths(child, &path, out);
            }
        }
        serde_json::Value::Array(items) => {
            for item in items {
                key_paths(item, &format!("{prefix}[]"), out);
            }
        }
        _ => {}
    }
}

fn current_keys() -> BTreeSet<String> {
    let value: serde_json::Value =
        serde_json::from_slice(&project_to_json(&full_project(), false).unwrap()).unwrap();
    let mut keys = BTreeSet::new();
    key_paths(&value, "", &mut keys);
    keys
}

#[test]
fn every_fixture_opens_saves_and_reopens_identically() {
    let mut seen = 0;
    for entry in std::fs::read_dir(fixtures()).unwrap() {
        let path = entry.unwrap().path();
        if !path.to_string_lossy().ends_with(".slate.json") {
            continue;
        }
        seen += 1;
        let loaded = load_project_bytes(&std::fs::read(&path).unwrap())
            .unwrap_or_else(|error| panic!("{}: {error}", path.display()));
        assert!(loaded.read_only.is_none(), "{}", path.display());
        let saved = project_to_json(&loaded.project, true).unwrap();
        let reopened = load_project_bytes(&saved).unwrap();
        assert_eq!(reopened.file_version, CURRENT_SCHEMA_VERSION);
        assert_eq!(
            reopened.project,
            loaded.project,
            "{} changed on save",
            path.display()
        );
        assert!(!loaded.project.tracks.is_empty(), "{}", path.display());
    }
    assert!(seen >= 5, "expected the historical fixtures, found {seen}");
}

#[test]
fn the_current_fixture_is_exactly_what_this_build_writes() {
    let path = fixtures().join(format!("v{CURRENT_SCHEMA_VERSION}-current.slate.json"));
    let on_disk = load_project_bytes(&std::fs::read(&path).unwrap()).unwrap();
    assert_eq!(on_disk.project, full_project());
}

#[test]
fn renaming_or_removing_a_saved_field_needs_a_migration() {
    let recorded = std::fs::read_to_string(
        fixtures().join(format!("schema-v{CURRENT_SCHEMA_VERSION}-keys.txt")),
    )
    .unwrap();
    let recorded: BTreeSet<String> = recorded.lines().map(str::to_owned).collect();
    let current = current_keys();
    let missing: Vec<_> = recorded.difference(&current).collect();
    let added: Vec<_> = current.difference(&recorded).collect();
    assert!(
        missing.is_empty(),
        "Saved fields disappeared or were renamed: {missing:?}. Bump CURRENT_SCHEMA_VERSION, add a migration step in migrate.rs and a fixture, then regenerate the key list."
    );
    assert!(
        added.is_empty(),
        "New saved fields: {added:?}. With a serde default they need no migration: add them to the key list (run the ignored `regenerate_current_fixture` test)."
    );
}

#[test]
fn old_shapes_keep_their_meaning() {
    let open = |name: &str| {
        load_project_bytes(&std::fs::read(fixtures().join(name)).unwrap())
            .unwrap()
            .project
    };
    let pre_group = open("v0-pre-group.slate.json");
    assert!(
        pre_group
            .tracks
            .iter()
            .all(|t| t.group_id.is_none() && !t.muted && !t.solo)
    );
    assert_eq!(pre_group.master, Default::default());
    assert!(pre_group.tracks.iter().all(|track| track.sends.is_empty()));
    let pre_channels = open("v0-pre-input-channels.slate.json");
    let vocal = pre_channels
        .tracks
        .iter()
        .find(|t| t.kind == TrackKind::Audio)
        .unwrap();
    assert_eq!(vocal.record_input_channels, RecordInputChannels::default());
    let pre_state = open("v0-pre-plugin-state.slate.json");
    assert!(
        pre_state
            .tracks
            .iter()
            .filter_map(|t| t.live_clap())
            .all(|i| i.state.is_none())
    );
    // Schema 1 stored one `live_clap` object; it becomes a one-item list
    // with the same state blob.
    let v1 = open("v1-current.slate.json");
    let synth = v1.tracks.iter().find(|t| t.name == "Synth").unwrap();
    assert_eq!(synth.live_inserts.len(), 1);
    assert_eq!(
        synth.live_inserts[0].class_id,
        "org.surge-synth-team.surge-xt"
    );
    assert!(synth.live_inserts[0].state.is_some());
    // Schema 2 inserts had no uid; migration gives each a fixed one.
    let v2 = open("v2-current.slate.json");
    let synth = v2.tracks.iter().find(|t| t.name == "Synth").unwrap();
    assert_eq!(
        synth.live_inserts[0].uid,
        daw_core::model::legacy_insert_uid(synth.id, 0)
    );
    assert_eq!(
        open("v2-current.slate.json").tracks,
        v2.tracks,
        "migration is deterministic"
    );
    // Schema 3 (launch 06) had returns, sends and a master channel but no
    // insert uids: migration to 4 keeps the mix and gives every insert,
    // including any on a return, a fixed uid.
    let v3 = open("v3-current.slate.json");
    let synth = v3.tracks.iter().find(|t| t.name == "Synth").unwrap();
    assert_eq!(
        synth.live_inserts[0].uid,
        daw_core::model::legacy_insert_uid(synth.id, 0)
    );
    let ret = v3
        .tracks
        .iter()
        .find(|t| t.kind == TrackKind::Return)
        .unwrap();
    assert_eq!(ret.name, "A Return");
    let vocal = v3.tracks.iter().find(|t| t.name == "Vocal").unwrap();
    assert_eq!(vocal.sends, vec![TrackSend::post_fader(ret.id, 0.5)]);
    assert!(!v3.master.effects.is_empty());
    assert!((v3.master.volume - 0.9).abs() < 1e-6);
    let wave1 = open("v0-wave1.slate.json");
    assert!(
        wave1
            .tracks
            .iter()
            .any(|t| t.instrument.as_ref().is_some_and(|i| i.drum_rack.is_some()))
    );
    let early = open("v0-blank-input-no-name.slate.json");
    assert_eq!(early.name, "Untitled");
    assert!(
        early.tracks.iter().all(|t| t.record_input.is_none()),
        "blank input means automatic"
    );
}

/// Writes the current fixture and key list. Run after an intentional,
/// migration-backed model change:
/// `cargo test -p daw-core --test project_fixtures -- --ignored regenerate`
#[test]
#[ignore]
fn regenerate_current_fixture() {
    std::fs::write(
        fixtures().join(format!("v{CURRENT_SCHEMA_VERSION}-current.slate.json")),
        project_to_json(&full_project(), true).unwrap(),
    )
    .unwrap();
    let keys = current_keys().into_iter().collect::<Vec<_>>().join("\n");
    std::fs::write(
        fixtures().join(format!("schema-v{CURRENT_SCHEMA_VERSION}-keys.txt")),
        keys + "\n",
    )
    .unwrap();
}

/// Launch 09: reverse, repitch and pad regions are additive. A project that
/// uses them round-trips at the current schema version, and one that does
/// not writes none of the new keys (so existing fixtures stay byte-stable).
#[test]
fn clip_tool_fields_are_additive_and_round_trip_without_a_schema_bump() {
    let plain = String::from_utf8(project_to_json(&full_project(), false).unwrap()).unwrap();
    for key in ["reversed", "pitch_semitones", "fine_cents", "\"region\""] {
        assert!(!plain.contains(key), "{key} must be omitted at its default");
    }
    let mut project = full_project();
    let audio = project
        .tracks
        .iter_mut()
        .flat_map(|track| track.clips.iter_mut())
        .find_map(|clip| match &mut clip.kind {
            ClipKind::Audio(audio) => Some(audio),
            ClipKind::Midi(_) => None,
        })
        .expect("the fixture has an audio clip");
    audio.reversed = true;
    audio.pitch_semitones = -5.0;
    audio.fine_cents = 20.0;
    let pad = &mut project
        .tracks
        .iter_mut()
        .find_map(|track| track.instrument.as_mut()?.drum_rack.as_mut())
        .expect("the fixture has a drum rack")
        .pads[3];
    pad.region = Some(daw_core::PadRegion {
        start_frame: 4800,
        end_frame: 9600,
        rate: 48_000,
    });
    let saved = project_to_json(&project, true).unwrap();
    let loaded = load_project_bytes(&saved).unwrap();
    assert_eq!(loaded.file_version, CURRENT_SCHEMA_VERSION);
    assert!(loaded.read_only.is_none());
    assert_eq!(loaded.project, project);
}

/// Launch 13: the frozen render is additive. A live project writes none of
/// the new keys (existing fixtures stay byte-stable), a frozen track round-
/// trips through save and load, and pre-13 projects without the key load
/// with `frozen == None`.
#[test]
fn frozen_render_is_additive_and_round_trips_without_a_schema_bump() {
    let plain = String::from_utf8(project_to_json(&full_project(), false).unwrap()).unwrap();
    assert!(
        !plain.contains("\"frozen\""),
        "frozen must be omitted at its default"
    );

    let mut project = full_project();
    let track = project
        .tracks
        .iter_mut()
        .find(|track| track.kind == TrackKind::Midi)
        .expect("the fixture has a MIDI track");
    track.frozen = Some(daw_core::FrozenRender {
        path: PathBuf::from("media/Drums frozen.wav"),
        frames: 48_000,
    });
    let saved = project_to_json(&project, true).unwrap();
    let loaded = load_project_bytes(&saved).unwrap();
    assert_eq!(loaded.file_version, CURRENT_SCHEMA_VERSION);
    assert_eq!(loaded.project, project);
    // A pre-13 project without the key loads with `frozen == None`.
    let json = String::from_utf8(saved).unwrap();
    let mut value: serde_json::Value = serde_json::from_str(&json).unwrap();
    let tracks = value
        .as_object_mut()
        .expect("project JSON is an object")
        .get_mut("tracks")
        .expect("project has tracks")
        .as_array_mut()
        .expect("tracks is an array");
    for track in tracks {
        if let Some(object) = track.as_object_mut() {
            object.remove("frozen");
        }
    }
    let raw = serde_json::to_vec(&value).unwrap();
    let old = load_project_bytes(&raw).unwrap();
    assert_eq!(old.file_version, CURRENT_SCHEMA_VERSION);
    assert!(
        old.project
            .tracks
            .iter()
            .all(|track| track.frozen.is_none())
    );
}
