mod evidence;
use evidence::*;

use super::*;

#[allow(
    clippy::cognitive_complexity,
    clippy::too_many_lines,
    reason = "legibility ratchet: existing function with 727 lines and complexity 31"
)]
pub(super) fn check_tombs(summary: &Summary) -> Vec<Finding> {
    let mut findings = Vec::new();
    let mut bad = 0;
    for tomb in summary.log.iter().filter(|version| version.tomb) {
        let deleted = summary.acts.iter().any(|act| {
            act.dev as u8 == tomb.dev
                && act.deleted
                && act.op <= tomb.op
                && (tomb_path_meets(
                    summary,
                    tomb,
                    &act.path,
                    act.key.as_deref() == Some(tomb.key.as_str()),
                ) || (act.key.as_deref() == Some(tomb.key.as_str())
                    && act.path
                        == format!(
                            "trash/{}",
                            tomb.path.rsplit('/').next().unwrap_or(&tomb.path)
                        ))
                    || (act.path
                        == format!(
                            "trash/{}",
                            tomb.path.rsplit('/').next().unwrap_or(&tomb.path)
                        )
                        && summary.acts.iter().any(|trashed| {
                            trashed.dev == act.dev
                                && trashed.renamed
                                && trashed.op <= act.op
                                && trashed.path == act.path
                                && trashed.from.as_deref() == Some(tomb.path.as_str())
                        })))
                && (act.kalem || delete_confirmed(summary, act, tomb.op))
        });
        if deleted {
            continue;
        }
        let s_path = placement_under_tomb(summary, tomb);
        let under = s_path
            .clone()
            .or_else(|| eol_respell_under_tomb(summary, tomb));
        let under_placement = under.is_some_and(|s_path| {
            let mut under = tomb.clone();
            under.path = s_path;
            let trash = format!(
                "trash/{}",
                under.path.rsplit('/').next().unwrap_or(&under.path)
            );
            summary.acts.iter().any(|act| {
                act.dev as u8 == tomb.dev
                    && act.deleted
                    && act.op <= tomb.op
                    && act.key.as_deref() == Some(tomb.key.as_str())
                    && (tomb_path_meets(summary, &under, &act.path, true) || act.path == trash)
                    && (act.kalem || delete_confirmed(summary, act, tomb.op))
            })
        });
        if under_placement {
            continue;
        }
        let rewritten = summary.batches.iter().any(|batch| {
            batch.dev as u8 == tomb.dev
                && batch.op == tomb.op
                && batch.writes.iter().any(|(path, _, _)| {
                    path != &tomb.path
                        && crate::crypto::unicode::fold_path(path)
                            == crate::crypto::unicode::fold_path(&tomb.path)
                })
        });
        if rewritten {
            continue;
        }
        let merged = summary.batches.iter().any(|batch| {
            batch.dev as u8 == tomb.dev
                && batch.op <= tomb.op
                && batch
                    .copies
                    .iter()
                    .any(|(original, _)| original == &tomb.path)
        });
        if merged {
            continue;
        }
        let use_this = summary.answers.iter().any(|answer| {
            answer.dev as u8 == tomb.dev
                && answer.op <= tomb.op
                && answer.ask == AskKind::FirstSync
                && answer.choice == crate::engine::Choice::UseThis
        });
        if use_this {
            continue;
        }
        let changed = summary.acts.iter().any(|act| {
            act.dev as u8 == tomb.dev
                && !act.created
                && !act.deleted
                && (act.path == tomb.path || s_path.as_deref() == Some(act.path.as_str()))
                && act.op <= tomb.op
                && act.key.as_ref().is_some_and(|key| {
                    *key != tomb.key
                        && summary.puts.iter().any(|put| {
                            !put.tomb
                                && (put.stored || put.lost)
                                && put.key == *key
                                && put.op >= act.op
                        })
                })
        });
        if changed {
            continue;
        }
        let changed_spelling = summary.acts.iter().any(|act| {
            act.dev as u8 == tomb.dev
                && dev_insensitive(summary, tomb.dev as usize)
                && !act.created
                && !act.deleted
                && act.path != tomb.path
                && crate::crypto::unicode::fold_path(&act.path)
                    == crate::crypto::unicode::fold_path(&tomb.path)
                && act.op <= tomb.op
                && act.key.as_ref().is_some_and(|key| {
                    *key != tomb.key
                        && summary.puts.iter().any(|put| {
                            !put.tomb
                                && (put.stored || put.lost)
                                && put.key == *key
                                && put.op >= act.op
                        })
                })
                && summary.batches.iter().any(|batch| {
                    batch.dev as u8 == tomb.dev
                        && act.op <= batch.op
                        && batch.op <= tomb.op
                        && batch.renames.iter().any(|(from, _)| from == &act.path)
                })
        });
        if changed_spelling {
            continue;
        }
        let crossed = summary.acts.iter().any(|act| {
            act.dev as u8 == tomb.dev
                && !act.deleted
                && moved_from_tomb(summary, tomb, s_path.as_deref(), act)
                && act.op <= tomb.op
                && act.key.as_ref().is_some_and(|key| {
                    *key != tomb.key
                        && summary.puts.iter().any(|put| {
                            put.dev as u8 == tomb.dev
                                && !put.tomb
                                && put.stored
                                && put.key == *key
                                && put.op <= tomb.op
                        })
                })
        });
        if crossed {
            continue;
        }
        let crossed_dodge = summary.acts.iter().any(|act| {
            act.dev as u8 == tomb.dev
                && !act.deleted
                && moved_from_tomb(summary, tomb, s_path.as_deref(), act)
                && act.op <= tomb.op
                && act.key.as_ref().is_some_and(|key| *key != tomb.key)
                && summary.batches.iter().any(|batch| {
                    batch.dev as u8 == tomb.dev
                        && act.op <= batch.op
                        && batch.op <= tomb.op
                        && batch.renames.iter().any(|(from, to)| {
                            from == &act.path
                                && summary.puts.iter().any(|put| {
                                    put.dev as u8 == tomb.dev
                                        && !put.tomb
                                        && put.stored
                                        && put.op <= tomb.op
                                        && crate::crypto::unicode::fold_path(&put.path)
                                            == crate::crypto::unicode::fold_path(to)
                                })
                        })
                })
        });
        if crossed_dodge {
            continue;
        }
        let lineage: BTreeSet<Marker> = summary
            .log
            .iter()
            .filter(|version| version.key == tomb.key)
            .flat_map(|version| version.markers.iter().copied())
            .collect();
        let reclobbered = !lineage.is_empty()
            && summary.acts.iter().any(|act| {
                act.dev as u8 == tomb.dev
                    && !act.kalem
                    && !act.deleted
                    && !act.created
                    && !act.renamed
                    && !act.folder
                    && act.path == tomb.path
                    && act.op <= tomb.op
                    && act.key.as_ref().is_some_and(|key| *key != tomb.key)
                    && summary.drops.iter().any(|drop| {
                        drop.dev as u8 == tomb.dev
                            && matches!(drop.cause, crate::sim::world::DropCause::Delete)
                            && act.op <= drop.op
                            && drop.op <= tomb.op
                            && !drop.markers.is_disjoint(&lineage)
                    })
            });
        if reclobbered {
            continue;
        }
        let moved_clobbered = !lineage.is_empty()
            && summary.acts.iter().any(|moved| {
                moved.dev as u8 == tomb.dev
                    && moved.renamed
                    && !moved.deleted
                    && !moved.created
                    && !moved.folder
                    && moved.from.is_some()
                    && moved.key.as_deref() == Some(tomb.key.as_str())
                    && moved.op <= tomb.op
                    && summary.acts.iter().any(|clobber| {
                        clobber.dev as u8 == tomb.dev
                            && !clobber.kalem
                            && clobber.renamed
                            && !clobber.deleted
                            && !clobber.created
                            && !clobber.folder
                            && clobber.path == moved.path
                            && clobber.key.as_ref().is_some_and(|key| *key != tomb.key)
                            && moved.op <= clobber.op
                            && clobber.op <= tomb.op
                    })
                    && summary.drops.iter().any(|drop| {
                        drop.dev as u8 == tomb.dev
                            && matches!(drop.cause, crate::sim::world::DropCause::Delete)
                            && moved.op <= drop.op
                            && drop.op <= tomb.op
                            && !drop.markers.is_disjoint(&lineage)
                    })
            });
        if moved_clobbered {
            continue;
        }
        let broke_moved = summary.acts.iter().any(|broke| {
            broke.dev as u8 == tomb.dev
                && !broke.kalem
                && !broke.renamed
                && !broke.deleted
                && !broke.created
                && !broke.folder
                && broke.path == tomb.path
                && broke.op <= tomb.op
                && broke.key.as_ref().is_some_and(|key| *key != tomb.key)
                && summary.acts.iter().any(|moved| {
                    moved.dev as u8 == tomb.dev
                        && moved.renamed
                        && !moved.deleted
                        && !moved.created
                        && !moved.folder
                        && moved.from.as_deref() == Some(tomb.path.as_str())
                        && broke.op <= moved.op
                        && moved.op <= tomb.op
                        && summary.puts.iter().any(|put| {
                            put.dev as u8 == tomb.dev
                                && !put.tomb
                                && put.stored
                                && put.base.is_none()
                                && put.key != tomb.key
                                && put.path == moved.path
                                && moved.op < put.op
                                && put.op <= tomb.op
                        })
                })
        });
        if broke_moved {
            continue;
        }
        let broke_dodged = summary.acts.iter().any(|broke| {
            broke.dev as u8 == tomb.dev
                && !broke.kalem
                && !broke.renamed
                && !broke.deleted
                && !broke.created
                && !broke.folder
                && broke.path == tomb.path
                && broke.op <= tomb.op
                && broke.key.as_ref().is_some_and(|key| *key != tomb.key)
                && summary.batches.iter().any(|batch| {
                    batch.dev as u8 == tomb.dev
                        && broke.op < batch.op
                        && batch.op <= tomb.op
                        && batch.renames.iter().any(|(from, to)| {
                            from == &tomb.path
                                && summary.puts.iter().any(|put| {
                                    put.dev as u8 == tomb.dev
                                        && !put.tomb
                                        && put.stored
                                        && put.base.is_none()
                                        && put.key != tomb.key
                                        && put.path == *to
                                        && batch.op <= put.op
                                        && put.op <= tomb.op
                                })
                        })
                })
        });
        if broke_dodged {
            continue;
        }
        let broke_recreated = summary.acts.iter().any(|broke| {
            broke.dev as u8 == tomb.dev
                && !broke.kalem
                && !broke.renamed
                && !broke.deleted
                && !broke.created
                && !broke.folder
                && broke.path == tomb.path
                && broke.op <= tomb.op
                && broke.key.as_ref().is_some_and(|key| *key != tomb.key)
                && summary.puts.iter().any(|put| {
                    put.dev as u8 == tomb.dev
                        && !put.tomb
                        && put.stored
                        && put.base.is_none()
                        && put.key != tomb.key
                        && put.path == tomb.path
                        && tomb.op <= put.op
                })
        });
        if broke_recreated {
            continue;
        }
        let replaced_markers = summary
            .log
            .iter()
            .find(|replaced| {
                !replaced.tomb
                    && replaced.key == tomb.key
                    && tomb.base.as_ref() == Some(&(replaced.stamp_c, replaced.stamp_d.clone()))
            })
            .map(|replaced| &replaced.markers)
            .filter(|markers| !markers.is_empty());
        let broke_dodged_late = replaced_markers.is_some_and(|replaced_markers| {
            summary.acts.iter().any(|broke| {
                broke.dev as u8 == tomb.dev
                    && !broke.kalem
                    && !broke.renamed
                    && !broke.deleted
                    && !broke.created
                    && !broke.folder
                    && broke.path == tomb.path
                    && broke.op <= tomb.op
                    && broke.key.as_ref().is_some_and(|key| *key != tomb.key)
                    && summary.batches.iter().any(|batch| {
                        batch.dev as u8 == tomb.dev
                            && broke.op < batch.op
                            && batch.op <= tomb.op
                            && batch.renames.iter().any(|(from, to)| {
                                from == &tomb.path
                                    && summary.puts.iter().any(|put| {
                                        put.dev as u8 == tomb.dev
                                            && !put.tomb
                                            && put.stored
                                            && put.base.is_none()
                                            && put.key != tomb.key
                                            && put.path == *to
                                            && tomb.op < put.op
                                            && replaced_markers.is_subset(&put.markers)
                                    })
                            })
                    })
            })
        });
        if broke_dodged_late {
            continue;
        }
        let deduped = tomb.ident.is_none()
            && (dev_insensitive(summary, tomb.dev as usize) || placed_into_scope(summary, tomb))
            && summary
                .log
                .iter()
                .find(|replaced| {
                    !replaced.tomb
                        && replaced.key == tomb.key
                        && tomb.base.as_ref() == Some(&(replaced.stamp_c, replaced.stamp_d.clone()))
                })
                .and_then(|replaced| replaced.blake3)
                .is_some_and(|bytes| {
                    summary.log.iter().any(|copy| {
                        !copy.tomb
                            && copy.key != tomb.key
                            && copy.ident.is_some()
                            && copy.blake3 == Some(bytes)
                            && copy.seq < tomb.seq
                    })
                });
        if deduped {
            continue;
        }
        let clobbered = !lineage.is_empty()
            && summary.acts.iter().any(|clobber| {
                clobber.dev as u8 == tomb.dev
                    && !clobber.kalem
                    && clobber.renamed
                    && !clobber.deleted
                    && !clobber.created
                    && !clobber.folder
                    && clobber.path == tomb.path
                    && clobber.op <= tomb.op
                    && clobber.key.as_ref().is_some_and(|key| *key != tomb.key)
                    && held_tomb_bytes(summary, tomb, &clobber.path, clobber.op)
                    && summary.drops.iter().any(|drop| {
                        drop.dev as u8 == tomb.dev
                            && matches!(drop.cause, crate::sim::world::DropCause::Delete)
                            && drop.op == clobber.op
                            && !drop.markers.is_disjoint(&lineage)
                    })
            });
        if clobbered {
            continue;
        }
        let broke_moved_far = replaced_markers.is_some_and(|replaced_markers| {
            summary.acts.iter().any(|broke| {
                broke.dev as u8 == tomb.dev
                    && !broke.kalem
                    && !broke.renamed
                    && !broke.deleted
                    && !broke.created
                    && !broke.folder
                    && broke.op <= tomb.op
                    && (broke.broke || broke.key.as_ref().is_some_and(|key| *key != tomb.key))
                    && held_tomb_bytes(summary, tomb, &broke.path, broke.op)
                    && summary.acts.iter().any(|moved| {
                        moved.dev as u8 == tomb.dev
                            && moved.renamed
                            && !moved.deleted
                            && !moved.created
                            && !moved.folder
                            && moved.from.as_deref() == Some(broke.path.as_str())
                            && broke.op <= moved.op
                            && moved.op <= tomb.op
                            && moved.key.as_ref().is_some_and(|key| *key != tomb.key)
                            && adopted_after_move(summary, tomb, moved, replaced_markers)
                    })
            })
        });
        if broke_moved_far {
            continue;
        }
        let changed_joined = replaced_markers.is_some_and(|replaced_markers| {
            summary.acts.iter().any(|act| {
                act.dev as u8 == tomb.dev
                    && !act.created
                    && !act.deleted
                    && !act.renamed
                    && !act.folder
                    && act.op <= tomb.op
                    && held_tomb_bytes(summary, tomb, &act.path, act.op)
                    && act.key.as_ref().is_some_and(|key| {
                        *key != tomb.key
                            && summary.log.iter().any(|version| {
                                !version.tomb && version.key == *key && version.seq < tomb.seq
                            })
                    })
                    && joined_with_copy(summary, tomb, act, replaced_markers)
            })
        });
        if changed_joined {
            continue;
        }
        let joined_late = replaced_markers.is_some_and(|replaced_markers| {
            summary.acts.iter().any(|act| {
                act.dev as u8 == tomb.dev
                    && !act.created
                    && !act.deleted
                    && !act.folder
                    && act.op <= tomb.op
                    && (if act.renamed {
                        act.from
                            .as_deref()
                            .is_some_and(|from| held_tomb_bytes(summary, tomb, from, act.op))
                    } else {
                        held_tomb_bytes(summary, tomb, &act.path, act.op)
                    })
                    && act.key.as_ref().is_some_and(|key| {
                        *key != tomb.key
                            && summary.log.iter().any(|version| {
                                !version.tomb && version.key == *key && version.seq < tomb.seq
                            })
                    })
                    && copied_after_act(summary, tomb, act, replaced_markers)
            })
        });
        if joined_late {
            continue;
        }
        let broke_onto_other = replaced_markers.is_some_and(|replaced_markers| {
            summary.acts.iter().any(|broke| {
                broke.dev as u8 == tomb.dev
                    && !broke.kalem
                    && !broke.renamed
                    && !broke.deleted
                    && !broke.created
                    && !broke.folder
                    && broke.op <= tomb.op
                    && (broke.broke || broke.key.as_ref().is_some_and(|key| *key != tomb.key))
                    && held_tomb_bytes(summary, tomb, &broke.path, broke.op)
                    && summary.acts.iter().any(|moved| {
                        moved.dev as u8 == tomb.dev
                            && !moved.kalem
                            && moved.renamed
                            && !moved.deleted
                            && !moved.created
                            && !moved.folder
                            && moved.from.as_deref() == Some(broke.path.as_str())
                            && broke.op <= moved.op
                            && moved.op <= tomb.op
                            && held_other_version(summary, tomb, &moved.path, moved.op)
                            && copied_after_act(summary, tomb, moved, replaced_markers)
                    })
            })
        });
        if broke_onto_other {
            continue;
        }
        let broke_dodged_spelt = replaced_markers.is_some_and(|replaced_markers| {
            summary.acts.iter().any(|broke| {
                broke.dev as u8 == tomb.dev
                    && !broke.kalem
                    && !broke.renamed
                    && !broke.deleted
                    && !broke.created
                    && !broke.folder
                    && broke.op <= tomb.op
                    && (broke.broke || broke.key.as_ref().is_some_and(|key| *key != tomb.key))
                    && held_tomb_bytes(summary, tomb, &broke.path, broke.op)
                    && summary.batches.iter().any(|batch| {
                        batch.dev as u8 == tomb.dev
                            && broke.op < batch.op
                            && batch.op <= tomb.op
                            && batch.renames.iter().any(|(from, to)| {
                                *from == broke.path
                                    && summary.puts.iter().any(|put| {
                                        put.dev as u8 == tomb.dev
                                            && !put.tomb
                                            && put.stored
                                            && put.base.is_none()
                                            && put.key != tomb.key
                                            && put.path == *to
                                            && tomb.op < put.op
                                            && replaced_markers.is_subset(&put.markers)
                                    })
                            })
                    })
            })
        });
        if broke_dodged_spelt {
            continue;
        }
        let crossed_unpaired = replaced_markers.is_some_and(|replaced_markers| {
            summary.acts.iter().any(|act| {
                act.dev as u8 == tomb.dev
                    && act.renamed
                    && !act.deleted
                    && !act.created
                    && !act.folder
                    && moved_from_tomb(summary, tomb, s_path.as_deref(), act)
                    && act.op <= tomb.op
                    && moved_off_base(summary, tomb, act)
                    && act.key.as_ref().is_some_and(|key| {
                        *key != tomb.key
                            && summary.puts.iter().any(|put| {
                                put.dev as u8 == tomb.dev
                                    && !put.tomb
                                    && put.stored
                                    && put.base.is_none()
                                    && put.key == *key
                                    && act.op < put.op
                                    && (put.path == act.path
                                        || (dev_insensitive(summary, tomb.dev as usize)
                                            && crate::crypto::unicode::fold_path(&put.path)
                                                == crate::crypto::unicode::fold_path(&act.path)))
                                    && replaced_markers.is_subset(&put.markers)
                            })
                    })
            })
        });
        if crossed_unpaired {
            continue;
        }
        let moved_copied_over = !lineage.is_empty()
            && summary.acts.iter().any(|moved| {
                moved.dev as u8 == tomb.dev
                    && moved.renamed
                    && !moved.deleted
                    && !moved.created
                    && !moved.folder
                    && moved.from.is_some()
                    && moved.key.as_deref() == Some(tomb.key.as_str())
                    && moved.op <= tomb.op
                    && summary.acts.iter().any(|clobber| {
                        clobber.dev as u8 == tomb.dev
                            && !clobber.kalem
                            && !clobber.renamed
                            && !clobber.deleted
                            && !clobber.created
                            && !clobber.folder
                            && clobber.path == moved.path
                            && clobber.key.as_ref().is_some_and(|key| *key != tomb.key)
                            && moved.op < clobber.op
                            && clobber.op <= tomb.op
                            && held_key_version(summary, tomb, &clobber.path, clobber.op)
                            && summary.drops.iter().any(|drop| {
                                drop.dev as u8 == tomb.dev
                                    && matches!(drop.cause, crate::sim::world::DropCause::Delete)
                                    && drop.op == clobber.op
                                    && !drop.markers.is_disjoint(&lineage)
                            })
                    })
            });
        if moved_copied_over {
            continue;
        }
        let adopted_opaque = tomb.ident.is_none()
            && replaced_markers.is_some_and(|replaced_markers| {
                adopted_and_created(summary, tomb, replaced_markers)
            });
        if adopted_opaque {
            continue;
        }
        let broke_dodged_same_op = replaced_markers.is_some_and(|replaced_markers| {
            summary.acts.iter().any(|broke| {
                broke.dev as u8 == tomb.dev
                    && !broke.kalem
                    && !broke.renamed
                    && !broke.deleted
                    && !broke.created
                    && !broke.folder
                    && broke.path == tomb.path
                    && broke.op <= tomb.op
                    && !broke.added.is_empty()
                    && broke.key.as_ref().is_some_and(|key| *key != tomb.key)
                    && held_tomb_bytes(summary, tomb, &broke.path, broke.op)
                    && summary.batches.iter().any(|batch| {
                        batch.dev as u8 == tomb.dev
                            && batch.op == broke.op
                            && batch.renames.iter().any(|(from, to)| {
                                *from == broke.path
                                    && summary.puts.iter().any(|put| {
                                        put.dev as u8 == tomb.dev
                                            && !put.tomb
                                            && put.stored
                                            && put.base.is_none()
                                            && put.key != tomb.key
                                            && put.path == *to
                                            && batch.op <= put.op
                                            && put.op <= tomb.op
                                            && put_seq(summary, put) < tomb.seq
                                            && broke.added.is_subset(&put.markers)
                                            && replaced_markers.is_subset(&put.markers)
                                    })
                            })
                    })
            })
        });
        if broke_dodged_same_op {
            continue;
        }
        let crossed_chain = summary.acts.iter().any(|act| {
            act.dev as u8 == tomb.dev
                && !act.deleted
                && moved_from_tomb(summary, tomb, s_path.as_deref(), act)
                && act.op <= tomb.op
                && act.key.as_ref().is_some_and(|key| *key != tomb.key)
                && dodge_chain(summary, tomb.dev as usize, &act.path, act.op, tomb.op)
                    .iter()
                    .any(|end| {
                        summary.puts.iter().any(|put| {
                            put.dev as u8 == tomb.dev
                                && !put.tomb
                                && put.stored
                                && put.base.is_none()
                                && put.key != tomb.key
                                && put.op <= tomb.op
                                && put_seq(summary, put) < tomb.seq
                                && crate::crypto::unicode::fold_path(&put.path)
                                    == crate::crypto::unicode::fold_path(end)
                        })
                    })
        });
        if crossed_chain {
            continue;
        }
        let broke_onto_pushed = replaced_markers.is_some_and(|replaced_markers| {
            summary.acts.iter().any(|broke| {
                broke.dev as u8 == tomb.dev
                    && !broke.kalem
                    && !broke.renamed
                    && !broke.deleted
                    && !broke.created
                    && !broke.folder
                    && broke.op <= tomb.op
                    && (broke.broke || broke.key.as_ref().is_some_and(|key| *key != tomb.key))
                    && held_tomb_bytes(summary, tomb, &broke.path, broke.op)
                    && summary.acts.iter().any(|moved| {
                        moved.dev as u8 == tomb.dev
                            && !moved.kalem
                            && moved.renamed
                            && !moved.deleted
                            && !moved.created
                            && !moved.folder
                            && moved.from.as_deref() == Some(broke.path.as_str())
                            && broke.op <= moved.op
                            && moved.op <= tomb.op
                            && pushed_as_target(summary, tomb, moved, replaced_markers)
                    })
            })
        });
        if broke_onto_pushed {
            continue;
        }
        bad += 1;
    }
    if bad > 0 {
        findings.push(Finding {
            check: "I3-tomb",
            detail: format!("{bad} tombstones without cause"),
        });
    }
    findings
}
