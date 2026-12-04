use super::*;

type Cell = (scenarios::Mix, u64, bool, u64);

fn exam_cell((mix, seed, hosted, delay): Cell) -> (World, Summary) {
    let ops = scenarios::gen_ops_mix(seed, 80, mix);
    let mut world = World::new(seed, hosted);
    world.run(&ops);
    if delay > 0 {
        world.advance(delay);
        world.settle();
    }
    let converged = world.quiesce();
    assert!(converged, "seed {seed} hosted={hosted} delay={delay}");
    let summary = Summary::gather(&mut world, converged);
    (world, summary)
}

type Plant = (&'static str, fn(&mut Summary));

fn excused_until_planted(cell: Cell, name: &str, plants: &[Plant]) {
    let (world, summary) = exam_cell(cell);
    let findings = check(&summary, &world.keys);
    assert!(!names(&findings, name), "{cell:?}: {findings:?}");
    for (label, plant) in plants {
        let (world, mut summary) = exam_cell(cell);
        plant(&mut summary);
        assert!(
            names(&check(&summary, &world.keys), name),
            "{cell:?}: {label} must raise {name}"
        );
    }
}

fn deleted_key(summary: &Summary, dev: usize, path: &str) -> String {
    summary
        .acts
        .iter()
        .find(|act| act.deleted && act.dev == dev && act.path == path)
        .and_then(|act| act.key.clone())
        .expect("the writer's delete")
}

fn rewrite_put(summary: &mut Summary, at: usize, bytes: &[u8]) {
    let edited = Some(B3::of(bytes));
    let (key, stamp_c, stamp_d) = {
        let put = &summary.puts[at];
        (put.key.clone(), put.stamp_c, put.stamp_d.clone())
    };
    summary.puts[at].blake3 = edited;
    for row in summary
        .log
        .iter_mut()
        .filter(|row| row.key == key && row.stamp_c == stamp_c && row.stamp_d == stamp_d)
    {
        row.blake3 = edited;
        row.eol_forms = None;
    }
}

fn push_back_live(summary: &mut Summary, key: &str) {
    let mut back = summary
        .log
        .iter()
        .rfind(|row| row.key == key && !row.tomb)
        .cloned()
        .expect("the key's live version");
    back.seq = summary.log.len();
    back.op = 80;
    back.at = u64::MAX;
    back.stamp_c = 9_999;
    summary.log.push(back);
}

fn remove_at(summary: &Summary, dev: usize, path: &str) -> (usize, usize) {
    summary
        .batches
        .iter()
        .enumerate()
        .find_map(|(at, batch)| {
            (batch.dev == dev)
                .then(|| batch.removes.iter().position(|(p, _, _, _)| p == path))
                .flatten()
                .map(|remove| (at, remove))
        })
        .expect("the remove")
}

fn rewrite_dropped(summary: &mut Summary, at: usize, path: &str) {
    let batch = &mut summary.batches[at];
    for dropped in batch.dropped.iter_mut().filter(|dropped| dropped.0 == path) {
        dropped.1 = B3::of(b"other words in the dropped file");
    }
    batch.eol_forms.clear();
}

const S455: &str = "manuscript/ch1/scene4.md";

fn s455_writer(summary: &Summary) -> WriterAct {
    summary
        .acts
        .iter()
        .find(|act| act.dev == 1 && act.broke && act.path == S455)
        .cloned()
        .expect("d1's fence break")
}

#[test]
fn s719_shifted_455_counts_a_fence_break_reconcile_gave_back() {
    let plants: &[Plant] = &[
        ("no adoption", |summary| {
            let writer = s455_writer(summary);
            summary
                .adoptions
                .retain(|adopted| !(adopted.dev == 1 && adopted.path == writer.path));
        }),
        ("another id at the path", |summary| {
            let writer = s455_writer(summary);
            summary.ident_snaps[writer.op][1].insert(S455.to_owned(), "simid99".to_owned());
        }),
        ("a return without the act's words", |summary| {
            let key = deleted_key(summary, 0, "trash/scene4.md");
            let writer = s455_writer(summary);
            for put in summary.puts.iter_mut().filter(|put| put.key == key) {
                put.markers.retain(|marker| !writer.added.contains(marker));
            }
            for row in summary.log.iter_mut().filter(|row| row.key == key) {
                row.markers.retain(|marker| !writer.added.contains(marker));
            }
        }),
    ];
    for (hosted, delay) in [(false, 0), (true, 0), (true, 1_000)] {
        excused_until_planted((scenarios::Mix::Shifted, 455, hosted, delay), "P3", plants);
    }
}

#[test]
fn s453_shifted_467_parks_a_trash_delete_behind_the_holder_s_lock() {
    let plants: &[Plant] = &[
        ("an unlocked holder", |summary| summary.locked[2].clear()),
        ("the key not pending", |summary| {
            let key = deleted_key(summary, 0, "trash/note6.md");
            summary.pending[2].remove(&key);
        }),
        ("no remove tried", |summary| {
            for batch in summary.batches.iter_mut().filter(|batch| batch.dev == 2) {
                batch
                    .removes
                    .retain(|(path, _, _, _)| path != "research/note6.md");
            }
        }),
        ("the key pushed back live", |summary| {
            let key = deleted_key(summary, 0, "trash/note6.md");
            push_back_live(summary, &key);
        }),
    ];
    excused_until_planted((scenarios::Mix::Shifted, 467, true, 0), "P3", plants);
}

const S474_COPY: &str = "manuscript/ch2/moved0.md";

fn s474_return(summary: &Summary) -> usize {
    let key = deleted_key(summary, 2, "manuscript/ch1/scene5.md");
    summary
        .puts
        .iter()
        .position(|put| put.key == key && put.stored && !put.tomb)
        .expect("the copy's push")
}

#[test]
fn s706_shifted_474_follows_the_engine_s_dodge_of_the_copy() {
    let (_, summary) = exam_cell((scenarios::Mix::Shifted, 474, true, 0));
    assert_eq!(
        summary.puts[s474_return(&summary)].path,
        "manuscript/ch2/moved0-2.md"
    );
    let plants: &[Plant] = &[
        ("no other key at the copy's name", |summary| {
            let ret = summary.puts[s474_return(summary)].key.clone();
            summary
                .log
                .retain(|row| row.key == ret || row.path != S474_COPY);
        }),
        ("no dodge rename", |summary| {
            for batch in summary.batches.iter_mut().filter(|batch| batch.dev == 2) {
                batch.renames.retain(|(from, _)| from != S474_COPY);
            }
        }),
        ("the source read another id", |summary| {
            for batch in summary.batches.iter_mut().filter(|batch| batch.dev == 2) {
                if let Some(source) = batch.sources.get_mut(S474_COPY) {
                    source.1 = Some("simid99".to_owned());
                }
            }
        }),
        ("the id left the copy before the delete", |summary| {
            summary.ident_snaps[55][2].remove(S474_COPY);
        }),
        ("a return with other bytes", |summary| {
            let ret = s474_return(summary);
            rewrite_put(summary, ret, b"bytes the copy never held");
        }),
    ];
    excused_until_planted((scenarios::Mix::Shifted, 474, true, 0), "P3", plants);
}

fn s739_remove(summary: &Summary) -> (usize, usize) {
    summary
        .batches
        .iter()
        .enumerate()
        .find_map(|(at, batch)| {
            (batch.dev == 2)
                .then(|| {
                    batch
                        .removes
                        .iter()
                        .position(|(path, _, _, _)| path.starts_with("Manuscript/ch1/scene5"))
                })
                .flatten()
                .map(|remove| (at, remove))
        })
        .expect("d2's out-of-scope remove")
}

#[test]
fn s720_standard_739_keys_an_out_of_scope_remove_by_its_path() {
    let plants: &[Plant] = &[
        ("no tomb of the path key", |summary| {
            let (at, remove) = s739_remove(summary);
            let proof = summary.batches[at].removes[remove].3.clone();
            summary.log.retain(|row| !(row.key == proof && row.tomb));
        }),
        ("citing the id line's key", |summary| {
            let (at, remove) = s739_remove(summary);
            let id = summary.batches[at].removes[remove]
                .2
                .clone()
                .expect("an id line");
            summary.batches[at].removes[remove].3 = id_key("manuscript/ch1/scene5.md", &id);
        }),
        ("no copy", |summary| {
            let (at, remove) = s739_remove(summary);
            let path = summary.batches[at].removes[remove].0.clone();
            summary.batches[at]
                .copies
                .retain(|(copied, _)| *copied != path);
        }),
    ];
    for hosted in [false, true] {
        excused_until_planted(
            (scenarios::Mix::Standard, 739, hosted, 0),
            "I3-remove",
            plants,
        );
    }
}

const S754_PLACED: &str = "manuscript/CH1/scene1-2.md";

#[test]
fn s721_standard_754_removes_a_placed_base_under_an_unseen_tomb() {
    let plants: &[Plant] = &[
        ("no placement", |summary| {
            let (at, _) = remove_at(summary, 0, S754_PLACED);
            for batch in summary.batches[..at]
                .iter_mut()
                .filter(|batch| batch.dev == 0)
            {
                batch
                    .renames
                    .retain(|(_, to)| to != "manuscript/ch1/scene1-2.md");
            }
        }),
        ("no stamp for the proof key", |summary| {
            let (at, remove) = remove_at(summary, 0, S754_PLACED);
            let proof = summary.batches[at].removes[remove].3.clone();
            summary.batches[at].stamps.remove(&proof);
            summary.batches[at]
                .entries
                .retain(|_, entry| entry.0 != proof);
        }),
        ("another key's id", |summary| {
            let (at, remove) = remove_at(summary, 0, S754_PLACED);
            summary.batches[at].removes[remove].2 = Some("simid99".to_owned());
            for dropped in summary.batches[at]
                .dropped
                .iter_mut()
                .filter(|dropped| dropped.0 == S754_PLACED)
            {
                dropped.3 = Some("simid99".to_owned());
            }
        }),
        ("edited bytes", |summary| {
            let (at, _) = remove_at(summary, 0, S754_PLACED);
            rewrite_dropped(summary, at, S754_PLACED);
        }),
    ];
    for delay in [0, 1_000] {
        excused_until_planted(
            (scenarios::Mix::Standard, 754, true, delay),
            "I3-remove",
            plants,
        );
    }
}

const S739_WINNER: &str = "Manuscript/ch1/scene5.md";

fn s739_winner(summary: &Summary) -> usize {
    summary
        .puts
        .iter()
        .position(|put| put.dev == 2 && put.path == S739_WINNER && !put.tomb)
        .expect("d2's push of the winner")
}

#[test]
fn s722_standard_739_pushes_its_fold_group_s_winner() {
    let plants: &[Plant] = &[
        ("an ident on the path-keyed push", |summary| {
            let at = s739_winner(summary);
            summary.puts[at].ident = Some("simid05".to_owned());
        }),
        ("an entry at the other twin", |summary| {
            let at = s739_winner(summary);
            let (op, key) = (summary.puts[at].op, summary.puts[at].key.clone());
            let mut entry = batch(op, 2);
            entry.entries.insert(
                "manuscript/ch1/scene5.md".to_owned(),
                (key, 1, "dddddddd".to_owned()),
            );
            summary.batches.insert(0, entry);
        }),
        ("a sighted rival at the fold", |summary| {
            let at = s739_winner(summary);
            let op = summary.puts[at].op;
            let mut rival = version(summary.log.len(), "f/rival", "manuscript/ch1/scene5.md");
            rival.op = op;
            summary.log.insert(0, rival);
            summary.puts[at].sighted.insert("f/rival".to_owned());
        }),
        ("another file's bytes", |summary| {
            let at = s739_winner(summary);
            summary.puts[at].blake3 = Some(B3::of(b"foreign bytes"));
        }),
    ];
    excused_until_planted((scenarios::Mix::Standard, 739, true, 0), "X-frozen", plants);
}

const S754_DODGED: &str = "manuscript/ch2/moved0-2.md";

#[test]
fn s723_standard_754_dodges_a_claim_that_left_under_its_tomb() {
    let plants: &[Plant] = &[
        ("an entry for the key", |summary| {
            let (at, remove) = remove_at(summary, 2, S754_DODGED);
            let key = summary.batches[at].removes[remove].3.clone();
            for batch in summary.batches.iter_mut().filter(|batch| {
                batch.dev == 2 && batch.renames.iter().any(|(_, to)| to == S754_DODGED)
            }) {
                batch.stamps.insert(key.clone(), (1, "dddddddd".to_owned()));
            }
        }),
        ("no refused create", |summary| {
            let (at, remove) = remove_at(summary, 2, S754_DODGED);
            let key = summary.batches[at].removes[remove].3.clone();
            for put in summary
                .puts
                .iter_mut()
                .filter(|put| put.dev == 2 && put.key == key && !put.stored)
            {
                put.lost = true;
            }
        }),
        ("citing another key", |summary| {
            let (at, remove) = remove_at(summary, 2, S754_DODGED);
            summary.batches[at].removes[remove].3 = "f/other".to_owned();
        }),
        ("the key live at the remove", |summary| {
            let (at, remove) = remove_at(summary, 2, S754_DODGED);
            let key = summary.batches[at].removes[remove].3.clone();
            push_back_live(summary, &key);
        }),
        ("no copy", |summary| {
            let (at, _) = remove_at(summary, 2, S754_DODGED);
            summary.batches[at]
                .copies
                .retain(|(copied, _)| copied != S754_DODGED);
        }),
        ("other bytes removed", |summary| {
            let (at, _) = remove_at(summary, 2, S754_DODGED);
            rewrite_dropped(summary, at, S754_DODGED);
        }),
    ];
    for delay in [61_000, 122_000] {
        excused_until_planted(
            (scenarios::Mix::Standard, 754, true, delay),
            "I3-rename",
            plants,
        );
    }
}

#[test]
fn s722_shifted_485_pushes_its_fold_group_s_winner() {
    for hosted in [false, true] {
        let (world, summary) = exam_cell((scenarios::Mix::Shifted, 485, hosted, 0));
        let findings = check(&summary, &world.keys);
        assert!(
            !names(&findings, "X-frozen"),
            "hosted={hosted}: {findings:?}"
        );
    }
}
