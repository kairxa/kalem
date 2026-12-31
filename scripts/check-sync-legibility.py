"""Quick-gate source tests for the sync crates and their app driver."""
from collections import Counter
from dataclasses import dataclass
import json
from pathlib import Path
import re
import subprocess
import sys

ROOT = Path(__file__).resolve().parents[1]
ENGINE = Path("crates/kalem-sync-engine/src")
CRYPTO = Path("crates/kalem-sync-crypto/src")
APP = Path("crates/kalem-sync-shell/src")
CORE = Path("crates/kalem-core/src")
AI = Path("crates/kalem-ai/src/ai")
COMMANDS = Path("src-tauri/src/commands")
CHECKPOINT_SOURCES = tuple(CORE / path for path in (
    "git.rs", "git/checkpoint.rs", "git/checkpoint_key.rs", "git/staging.rs", "project/history.rs",
))
BARRIER_SOURCES = (CORE / "fs.rs", CORE / "project", AI, COMMANDS)
CORE_INVARIANTS = {
    "E6 history checkpoint signing", "I-export", "I-live-tree", "I-refuse", "I-capture", "I-order",
    "I-whole",
}
OUTSIDE_SYNC = ("core/", "commands/")
OUTSIDE_FOR = {"I-wall-edge": ("commands/sync.rs",)}
ENGINE_MAP = Path("docs/sync-engine-map.md")
ORACLE_EXCUSES_DOC = Path("docs/sync-oracle-excuses.md")
ORACLE_EXCUSES_REGISTRY = Path("scripts/oracle-excuses.json")
HARNESS = "engine/harness.rs"

FILE_CAP = 1000
FILE_CEILINGS = {
    'plan/r5.rs': 1041,
}
CLIPPY_ROOTS = (ENGINE / "lib.rs", CRYPTO / "lib.rs", APP / "lib.rs")
CLIPPY_LEVEL = "#![cfg_attr(not(test), warn(clippy::too_many_lines, clippy::cognitive_complexity))]"
CLIPPY_LINTS = r"clippy\s*::\s*(too_many_lines|cognitive_complexity)\b"
CLIPPY_GROUPS = (r"\b(?:allow|expect)\s*\((?:[^()]|\([^()]*\))*?"
                 r"(?:\bclippy\s*::\s*(?:pedantic|nursery|all)\b|(?<!::)\bwarnings\b)")
CLIPPY_MANIFESTS = (Path("crates/kalem-sync-engine"), Path("crates/kalem-sync-crypto"), Path("crates/kalem-sync-shell"))
CLIPPY_ALLOWANCES = {
    ('app/account/auth.rs', 'recover_finish', 'too_many_lines'): 1,
    ('app/http/wire.rs', 'wire_attempt', 'too_many_lines'): 1,
    ('app/worker/books.rs', 'open_vault', 'too_many_lines'): 1,
    ('app/worker/drive_dispatch.rs', 'handle', 'cognitive_complexity'): 1,
    ('app/worker/drive_dispatch.rs', 'handle', 'too_many_lines'): 1,
    ('engine/complete/get.rs', 'complete_fetch_get', 'too_many_lines'): 1,
    ('engine/complete/get.rs', 'open_fetched', 'too_many_lines'): 1,
    ('engine/complete/put.rs', 'complete_put', 'cognitive_complexity'): 1,
    ('engine/complete/put.rs', 'complete_put', 'too_many_lines'): 1,
    ('engine/complete/view.rs', 'finalise_view', 'cognitive_complexity'): 1,
    ('engine/complete/view.rs', 'finalise_view', 'too_many_lines'): 1,
    ('engine/fetch/get_list.rs', 'build_get_list', 'cognitive_complexity'): 1,
    ('engine/fetch/get_list.rs', 'build_get_list', 'too_many_lines'): 1,
    ('engine/init.rs', 'new', 'too_many_lines'): 1,
    ('engine/local_apply.rs', 'complete_apply', 'cognitive_complexity'): 1,
    ('engine/local_apply.rs', 'complete_apply', 'too_many_lines'): 1,
    ('engine/local_apply.rs', 'complete_scan', 'too_many_lines'): 1,
    ('engine/plan_hook.rs', 'maybe_plan', 'too_many_lines'): 1,
    ('engine/plan_hook.rs', 'post_plan', 'cognitive_complexity'): 1,
    ('engine/plan_hook.rs', 'post_plan', 'too_many_lines'): 1,
    ('engine/poll.rs', 'next_wake', 'cognitive_complexity'): 1,
    ('engine/push.rs', 'poll_push', 'too_many_lines'): 1,
    ('plan/bulk.rs', 'count', 'cognitive_complexity'): 1,
    ('plan/claims.rs', 'plan_claim_renames', 'cognitive_complexity'): 1,
    ('plan/claims.rs', 'plan_claim_renames', 'too_many_lines'): 1,
    ('plan/first.rs', 'plan_first_sync', 'cognitive_complexity'): 1,
    ('plan/first.rs', 'plan_first_sync', 'too_many_lines'): 1,
    ('plan/first/answers.rs', 'apply_first_answer', 'too_many_lines'): 1,
    ('plan/key.rs', 'plan_key', 'cognitive_complexity'): 1,
    ('plan/key.rs', 'plan_key', 'too_many_lines'): 1,
    ('plan/layout.rs', 'layout', 'cognitive_complexity'): 1,
    ('plan/layout.rs', 'layout', 'too_many_lines'): 1,
    ('plan/placements.rs', 'plan_placements', 'cognitive_complexity'): 1,
    ('plan/placements.rs', 'plan_placements', 'too_many_lines'): 1,
    ('plan/r5.rs', 'plan_r5', 'cognitive_complexity'): 1,
    ('plan/r5.rs', 'plan_r5', 'too_many_lines'): 1,
    ('plan/receive.rs', 'merge_fields', 'cognitive_complexity'): 1,
    ('plan/receive.rs', 'merge_fields', 'too_many_lines'): 1,
    ('plan/round.rs', 'plan', 'cognitive_complexity'): 1,
    ('plan/round.rs', 'plan', 'too_many_lines'): 1,
    ('plan/sender.rs', 'order', 'cognitive_complexity'): 1,
    ('plan/sender.rs', 'order', 'too_many_lines'): 1,
    ('sim/contract.rs', 'uploads', 'cognitive_complexity'): 1,
    ('sim/contract.rs', 'uploads', 'too_many_lines'): 1,
    ('sim/local/scan.rs', 'scan', 'cognitive_complexity'): 1,
    ('sim/local/scan.rs', 'scan', 'too_many_lines'): 1,
    ('sim/oracle/i2.rs', 'check_i2', 'cognitive_complexity'): 1,
    ('sim/oracle/i2.rs', 'check_i2', 'too_many_lines'): 1,
    ('sim/oracle/p1_p2.rs', 'p1_excused', 'too_many_lines'): 1,
    ('sim/oracle/p3.rs', 'check_p3', 'cognitive_complexity'): 1,
    ('sim/oracle/p3.rs', 'check_p3', 'too_many_lines'): 1,
    ('sim/oracle/p4.rs', 'check_p4', 'too_many_lines'): 1,
    ('sim/oracle/renames.rs', 'check_renames', 'cognitive_complexity'): 1,
    ('sim/oracle/renames.rs', 'check_renames', 'too_many_lines'): 1,
    ('sim/oracle/summary.rs', 'gather', 'too_many_lines'): 1,
    ('sim/oracle/tombs.rs', 'check_tombs', 'cognitive_complexity'): 1,
    ('sim/oracle/tombs.rs', 'check_tombs', 'too_many_lines'): 1,
    ('sim/scenarios.rs', 'gen_ops_mix', 'too_many_lines'): 1,
    ('sim/world/drive.rs', 'run_staged', 'cognitive_complexity'): 1,
    ('sim/world/drive.rs', 'run_staged', 'too_many_lines'): 1,
    ('sim/world/effects.rs', 'apply_effect', 'cognitive_complexity'): 1,
    ('sim/world/effects.rs', 'apply_effect', 'too_many_lines'): 1,
    ('sim/world/quiesce.rs', 'quiesce_inner', 'cognitive_complexity'): 1,
    ('sim/world/quiesce.rs', 'quiesce_inner', 'too_many_lines'): 1,
    ('state.rs', 'parse_with_migration_stats', 'too_many_lines'): 1,
    ('state/history.rs', 'decode', 'cognitive_complexity'): 1,
}

UNDOCUMENTED = set()
UNREGISTERED = set()

class Pattern(str):
    word_sets: tuple[frozenset[str], ...]

    def __new__(cls, text: str, word_sets: tuple[frozenset[str], ...] = ()):
        obj = super().__new__(cls, text)
        obj.word_sets = word_sets
        return obj


def _rust_word_sets(text: str) -> tuple[frozenset[str], ...]:
    words = frozenset(p for p in re.findall(r"\w+|::|=>|[+|]=|[^\s]", text) if p.isidentifier())
    return (words,) if words else ()


def any_of(*patterns: str) -> str:
    combined = "|".join(patterns)
    sets: list[frozenset[str]] = []
    for pat in patterns:
        if isinstance(pat, Pattern) and pat.word_sets:
            sets.extend(pat.word_sets)
        else:
            return combined
    return Pattern(combined, tuple(sets))


def excluding(lookahead: str, inner: str) -> str:
    combined = lookahead + inner
    if isinstance(inner, Pattern) and inner.word_sets:
        return Pattern(combined, inner.word_sets)
    return combined


@dataclass(frozen=True)
class Guard:
    """A pattern and its owners. An owner `file::*` names every function in
    that file. A match whose `skip` group took part is not a use."""
    pattern: str
    owners: tuple[str, ...]
    exceptions: tuple[tuple[str, int], ...] = ()
    required_word_sets: tuple[frozenset[str], ...] = ()

    def __post_init__(self):
        if not self.required_word_sets and isinstance(self.pattern, Pattern):
            object.__setattr__(self, "required_word_sets", self.pattern.word_sets)

    def owns(self, owner):
        if "::" in owner:
            file_part = owner.rsplit("::", 1)[0]
            names = {owner, file_part + "::*"}
            if "/" in file_part:
                names.add(file_part.split("/", 1)[0] + "/*")
        else:
            names = {owner}
        if names & set(self.owners):
            return True
        return "*" in self.owners and not any("!" + name in self.owners for name in names)

def rust(text):
    """Match Rust tokens across whitespace and stripped comments."""
    parts = re.findall(r"\w+|::|=>|[+|]=|[^\s]", text)
    pattern = r"\s*".join(rf"\b{p}\b" if p.isidentifier() else re.escape(p) for p in parts)
    return Pattern(pattern + (r"(?!=)" if parts[-1] == "=" else ""), _rust_word_sets(text))

FS_RENAME = (r"\bfs\s*(?:\.|::)\s*rename(?:_once|_new|_new_once|_guarded)?\s*\("
             r"|\.\s*fs\s*\.\s*(?:rename|rename_once|rename_new|rename_new_once|rename_guarded)\s*\(")

def only(text, *owners, exceptions=()):
    return Guard(rust(text), owners, exceptions)

ASSIGN = r"\s*(?:[-+*/%&|^]|<<|>>)?=(?![=>])"

def mem_write(field):
    """`std::mem::{take,replace,swap}(&mut <receiver>field, ...)`."""
    receiver = r"(?:\w+(?:\s*\.\s*\w+)*)?" if field.startswith(".") else r"(?:\w+\s*\.\s*)*?"
    return Pattern(
        r"(?<![.\w])(?:(?:std|core)\s*::\s*)?(?:mem\s*::\s*)?(?:take|replace|swap)\s*\("
        r"(?:[^;()]|\([^()]*\))*?&\s*mut\s+(?:\*\s*)?" + receiver + rust(field) + r"\s*[,)]",
        _rust_word_sets(field),
    )

def mutations(field, methods=None):
    """Every write to a field: assignment, a mutating method, or std::mem."""
    write = ASSIGN if methods is None else ASSIGN + r"|\s*\.\s*(?:" + methods + r")\s*\("
    return Pattern(rf"(?:{rust(field)}(?:{write})|{mem_write(field)})", _rust_word_sets(field))

def assigned_except(field, *literals):
    """Writes to a field other than plain assignment of the given literals."""
    allowed = "|".join(rust(f"{field} = {literal}") + r"\s*[;},]" for literal in literals)
    return Pattern(rf"(?!{allowed}){mutations(field, OPTION_MUTATORS)}", _rust_word_sets(field))

MATCHES = r"(?P<skip>\bmatches\s*!\s*\((?:[^()]|\((?:[^()]|\([^()]*\))*\))*\))"
BRACED = r"\{(?:[^{}]|\{(?:[^{}]|\{[^{}]*\})*\})*\}"

def object_construction(variant, field, enum="RemoteObject"):
    return Pattern(
        MATCHES + "|" + rust(f"{enum}::{variant}") + r"\s*(?=\{[^{}]*?\b" + field + r"\b)"
        + BRACED + r"(?!\s*\)*\s*(?:=>|if\b|\||=(?![=>])))",
        (frozenset((enum, variant, field)),),
    )

MAP_MUTATORS = ("append|clear|clone_from|drain|entry|extend|extract_if|first_entry|get_mut|insert|"
                "iter_mut|last_entry|pop|pop_first|pop_last|push|range_mut|remove|remove_entry|retain|"
                "split_off|truncate|values_mut")
OPTION_MUTATORS = "as_mut|clone_from|get_or_insert|get_or_insert_with|insert|replace|take"
HISTORY = "engine/history_read.rs::"
HISTORY_WALK = "engine/history_read/walk.rs::"
HISTORY_DAMAGE = "engine/history_read/damage.rs::"
DAMAGE_STATE = "state/history_damage.rs::"
COMPLETE_GET = "engine/complete/get.rs::"
COMPLETE_VIEW = "engine/complete/view.rs::"
COMPLETE_CONFIRM = "engine/complete/confirm.rs::"
PRECONDITION = "engine/complete/precondition.rs::"
EPOCH = "engine/epoch.rs::"
FETCH = "engine/fetch.rs::"
FETCH_PAGE = "engine/fetch/page.rs::"
GET_LIST = "engine/fetch/get_list.rs::"
POLL = "engine/poll.rs::"
PUSH = "engine/push.rs::"
PUSH_FLOORS = "engine/push/floors.rs::"
PUSH_SEAL = "engine/push/seal.rs::"
STATUS = "engine/status.rs::"
PLAN_HOOK = "engine/plan_hook.rs::"
LOCAL_APPLY = "engine/local_apply.rs::"
GOV = "gov.rs::"
FINALISE = COMPLETE_VIEW + "finalise_view"
WRITE_HISTORY = "engine/history_write.rs::"
BLOB_PROOF = "engine/blob_proof.rs::"
BLOB_MARKER = "engine/blob_proof/marker.rs::"
CONFIRM_HISTORY = "engine/history_write/recovery.rs::confirm_history_append"
INVENTORY = HISTORY + "reconcile_history_inventory"
LIVE_GAPS = HISTORY + "reconcile_live_gaps"
PAGE_FAULT = FETCH_PAGE + "complete_page_fault"
FINISH_JUDGED = EPOCH + "finish_judged"
RETRY = STATUS + "apply_retry"
ACCOUNT = "gov/account.rs::adopt_account"
CHARGED = "gov/outcomes.rs::report_remote_stamped"
DOUBT_CHECK = GET_LIST + "doubt_recheck_due"
HISTORY_STATE = "state/history.rs::*"
NOTE_ACCOUNT_UNDATED = r"(?:[^();]|\((?:[^()]|\([^()]*\))*\))*?,\s*None\s*,?\s*\)"

CONSENT_STORE = "app/store/bindings.rs::"
CONSENT_WORKER = "app/worker/history_consent.rs::"
COMMIT_PATH = (
    "core/project/history.rs::commit_with",
    "core/git.rs::commit_version",
    "core/git.rs::commit_once",
    "core/git.rs::wake_checkpoint_worker",
    "core/git/checkpoint.rs::sign_checkpoint",
    "core/git/checkpoint.rs::wake_worker",
    "core/git/staging.rs::stage",
    "core/git/staging.rs::stage_deltas",
)
SIGNAL_PATH = COMMIT_PATH + ("app/worker/drive.rs::coalesced_wake",)
SETTLE = "core/project/settle.rs::"
SCAN = "core/project/syncapply/scan.rs::"
APPLY = "core/project/syncapply/apply.rs::"

HISTORY_FAULTS = (r"\bFault\s*::\s*(?:Busy|Budget|Lost|Cancelled|Edge|UnusableResponse|Refused|Stop|Quota"
                  r"|NoResend|HashMismatch|UploadExpired|CursorExpired)\b")
HISTORY_WRITER = ("engine/history_write.rs::*", "engine/history_write/recovery.rs::*",
                  "engine/history_write/faults.rs::*", "engine/history_write/view.rs::*")
FAULT_CLASSIFIER = "engine/history_write/faults.rs::history_fault_action"
HISTORY_COMPLETIONS = (WRITE_HISTORY + "complete_history_write", WRITE_HISTORY + "complete_history_blob",
                       WRITE_HISTORY + "complete_history_blob_read",
                       "engine/history_write/recovery.rs::complete_history_exact_read")

ACTIVITY = "engine/complete/activity.rs::"

BLOB_DOOR = "engine/blob_proof/door.rs::"
FINISH = "engine/complete.rs::finish"

REGISTRY = {
    "I-vault-inventory": (
        only("parse_vaults(", "app/hosted/vaults.rs::parse_vaults",
             "app/hosted/vaults.rs::vaults_list", "app/hosted/vaults.rs::vaults_poll"),
        only("vaults_request(", "app/hosted/vaults.rs::vaults_request",
             "app/hosted/vaults.rs::vaults_list", "app/hosted/vaults.rs::vaults_poll"),
        only("vault_create_request(", "app/hosted/vaults.rs::vault_create_request",
             "app/hosted/vaults.rs::vault_create_once"),
        only("project_claim_key(", "crypto/derive.rs::project_claim_key",
             "app/worker/doors.rs::project_claim"),
        only("vaults_all_step(",), only("vaults_page(",),
    ),
    "I-project-scan": (
        only(".remember_project(", "app/hosted/discovery.rs::lookup"),
        Guard(mutations(".project_metadata", MAP_MUTATORS), (
            "app/worker/govs.rs::authenticate",
            "app/worker/govs.rs::remember_project",
            "app/worker/govs.rs::discovery_vault_gone",
            "app/worker/govs.rs::clear_project_metadata",
        )),
    ),
    "I-history-write-headers": (
        only("with_history_write_class(", "app/http.rs::with_history_write_class",
             "app/hosted/remote.rs::exchange_put"),
        only("with_history_conditions(", "app/http.rs::with_history_conditions",
             "app/hosted/remote.rs::exchange_put"),
    ),
    "E6 history counter": (
        only("HistoryKey::new(", "hist.rs::parse",
             "engine/history_write.rs::next_history_key_above", HISTORY_WALK + "take_manifest",
             HISTORY_DAMAGE + "writer_rows"),
        only("next_history_key(", "engine/history_write.rs::next_history_key"),
        Guard(mutations(".staged_counter"),
              ("engine/history_write/recovery.rs::note_staged_counter",)),
        only(".note_staged_counter(", WRITE_HISTORY + "save_history_intent",
             "engine/history_write/recovery.rs::restage_history"),
    ),
    "E6 history admission": (
        Guard(object_construction("HistoryAppend", "epoch", "RemoteOp"), (WRITE_HISTORY + "history_candidate",)),
        Guard(object_construction("HistoryBlobCreate", "epoch", "RemoteOp"), (WRITE_HISTORY + "history_candidate",)),
        Guard(mutations("history.outbox", OPTION_MUTATORS), (WRITE_HISTORY + "save_history_intent",
                                                            "engine/history_write/recovery.rs::record_history_publication",
                                                            "engine/history_write/recovery.rs::record_landed_history_publication",
                                                            "engine/history_write/recovery.rs::restage_history")),
        Guard(mutations("history.published", OPTION_MUTATORS), ("engine/history_write/recovery.rs::commit_history_publication",)),
        only(".record_landed_history_publication(", "engine/history_write/recovery.rs::confirm_landed_history_oid"),
        Guard(mutations("self.history_write.grant", OPTION_MUTATORS),
              (WRITE_HISTORY + "set_history_interval",)),
        only(".set_history_interval(", CONSENT_WORKER + "set_history_grant",
             CONSENT_WORKER + "take_history_boundary", "app/worker/closing.rs::begin_close"),
        only(".confirm_first(", "app/worker/history_replay.rs::publish"),
        Guard(r"\bhistory_repair\s*:(?!\s*(?:bool\b|_\s*,))", (STATUS + "status",)),

        Guard(mutations(".heads", MAP_MUTATORS),
              (HISTORY_WALK + "finish_history_head", HISTORY + "reconcile_archive_rows", CONFIRM_HISTORY,
               "state/history.rs::clear_head_markers")),
        only(".clear_head_markers(", FINALISE),
        only(".fenced_writes_stopped(", PUSH + "poll_push", WRITE_HISTORY + "history_cut_ready"),
    ),
    "I-history-restage": (
        Guard(rust("HistoryPublishHold::Conflict"),
              ("*", "!engine/history_write.rs::poll_history_write",
               "!engine/history_write/recovery.rs::restage_uncovered_cut")),
        only("publication_id(", "hist/codec.rs::publication_id",
             "engine/history_write/recovery.rs::history_publication_id"),
        only(".own_tip_matches_publication(",
             "engine/history_write/recovery.rs::publication_already_landed",
             "engine/history_write/recovery.rs::history_tip_matches_oid"),
        only(".confirm_landed_history_oid(", WRITE_HISTORY + "stage_history",
             "app/worker/history_replay.rs::publish"),
        only("SUPERSEDED_MAX"),
        only("SupersededAppends"),
        only("superseded_after_restage"),
        only("superseded_for_stage"),
        only("superseded_append_landed"),
        only("keep_newest"),
        only("drop_foreign_carry"),
        only("staged_trial"),
        Guard(mutations(".unsent_since_staged"),
              ("engine/history_write.rs::save_history_intent",
               "engine/history_write/recovery.rs::note_append_sent")),
        only("append_sent"),
    ),
    "I-history-read-waits": (
        Guard(rust("HistoryPublishHold::Conflict"),
              ("*", "!engine/history_write.rs::complete_history_blob_read"),
              exceptions=(("engine/history_write.rs::complete_history_blob_read", 1),)),
        Guard(mutations("history_write.disproved", OPTION_MUTATORS),
              ("engine/history_write/recovery.rs::wait_for_settled_round",
               WRITE_HISTORY + "clear_history_blob_work")),
        Guard(mutations("history_write.settled_rounds"),
              ("engine/history_write/recovery.rs::note_settled_round",)),
        only(".note_settled_round(", POLL + "end_round"),
        Guard(rust("last_settled"), ("*", "!engine/history_write.rs::*", "!engine/history_write/recovery.rs::*")),
    ),
    "I-history-transient": (
        Guard(HISTORY_FAULTS, ("*", *("!" + owner for owner in HISTORY_WRITER), FAULT_CLASSIFIER)),
        only("history_fault_action(", FAULT_CLASSIFIER, "engine/history_write/faults.rs::apply_history_fault"),
        Guard(rust(".apply_history_fault("), (),
              exceptions=tuple((owner, 1) for owner in HISTORY_COMPLETIONS)),
        Guard(mutations("history_write.budget_waits", MAP_MUTATORS), (),
              exceptions=(("engine/history_write/faults.rs::hold_history_key", 1),
                          ("engine/history_write/faults.rs::prune_history_budget_waits", 1))),
        Guard(rust("self.budget_hold(now, gov, &self.budget_send("), (),
              exceptions=((WRITE_HISTORY + "history_handoff", 1), (WRITE_HISTORY + "emit_history_write", 1),
                          (WRITE_HISTORY + "history_write_wake", 1),
                          ("engine/budget.rs::budget_gate", 1), ("engine/fetch.rs::poll_fetch", 1),
                          (POLL + "poll_step", 1))),
        Guard(rust(".history_budget_hold("), (),
              exceptions=(("engine/budget.rs::budget_hold", 1),)),
        Guard(mutations("history_write.hash_resent", MAP_MUTATORS),
              ("engine/history_write/faults.rs::apply_history_fault",
               "engine/history_write/faults.rs::retire_hash_resend")),
        only(".retire_hash_resend(", WRITE_HISTORY + "prove_history_blob",
             "engine/history_write/recovery.rs::commit_history_publication"),
        only("history_stopped(", "engine/history_write/faults.rs::history_stopped",
             exceptions=((WRITE_HISTORY + "history_send_blocked", 1), (WRITE_HISTORY + "history_write_wake", 1))),
        Guard(rust(".next_history_request("), (),
              exceptions=((WRITE_HISTORY + "history_candidate", 1),)),
        Guard(rust(".history_candidate("), (),
              exceptions=((WRITE_HISTORY + "emit_history_write", 1), (WRITE_HISTORY + "history_write_wake", 1))),
        only(".judge_unrecorded_stop(", "engine/receipt.rs::judge_remote"),
        only("records_stop(", "gov.rs::records_stop", "engine/receipt.rs::judge_unrecorded_stop",
             FAULT_CLASSIFIER),
        Guard(mutations(".cas_refused"),
              (WRITE_HISTORY + "save_history_intent", "engine/history_write/recovery.rs::note_append_sent",
               "engine/history_write/recovery.rs::recheck_refused_append")),
        only(".note_append_sent(", WRITE_HISTORY + "emit_history_write"),
        Guard(rust("HistoryPublishHold::Conflict"),
              ("*", *("!" + owner for owner in HISTORY_COMPLETIONS[:2])),
              exceptions=tuple((owner, 1) for owner in HISTORY_COMPLETIONS[:2])),
    ),
    "E6 history consent": (
        Guard(mutations(".history", OPTION_MUTATORS.removeprefix("as_mut|")),
              (CONSENT_STORE + "set_history_consent", CONSENT_STORE + "bind_at",
               CONSENT_STORE + "supersede_binding", "app/lib.rs::set_history_segments")),
        only(".history.as_mut(", CONSENT_STORE + "save_history_replay"),
        Guard(mutations(".history_grant", OPTION_MUTATORS),
              (CONSENT_WORKER + "set_history_grant", CONSENT_WORKER + "take_history_boundary")),
        only(".set_history_grant(", CONSENT_WORKER + "apply_history_consent",
             CONSENT_WORKER + "restore_history_consent"),
        only(".restore_history_consent(", "app/worker/books.rs::open_vault"),
        only("context_change =", exceptions=(("app/worker/drive_dispatch.rs::handle", 3),)),
    ),
    "E6 history checkpoint signing": (
        Guard(r"(?:\.|::)\s*sign_checkpoint\s*\(", ("core/git.rs::commit_once",)),
        only(".install_checkpoint(", CONSENT_WORKER + "apply_history_consent",
             CONSENT_WORKER + "restore_history_consent"),
        only(".wake_checkpoint_worker(", "core/project/history.rs::commit_with",
             "core/project/history.rs::flush_deferred"),
        Guard(r"\block\s*\((?!\s*&self\.(?:device|failed|track|held)\b)|"
              r"\b(?:try_lock|prepare_checkpoint_key|checkpoint_key|keyring|current_account|"
              r"ensure_ctx|exec_at|recv|recv_timeout|wait|sleep|block_on|send_blocking)\s*\(|"
              r"\b(?:sync|reqwest|keyring)\s*::",
              ("*", *("!" + owner for owner in SIGNAL_PATH))),
        Guard(r"\.\s*send\s*\(", ("*", *("!" + owner for owner in COMMIT_PATH))),
    ),
    "I-History-capture": (
        only("Repository::open_ext(", "app/history_capture/reader.rs::open"),
        only(".context.verify(", "app/history_capture/reader.rs::verified_tree"),
        only("with_background_io(", "app/history_capture/reader.rs::open",
             "app/history_capture/reader.rs::tip", "app/history_capture/reader.rs::discovery_turn",
             "app/history_capture/reader.rs::retry_tree",
             "app/history_capture/reader.rs::publication_tree", "app/history_capture/reader.rs::publication_blob",
             "app/history_capture/reader.rs::turn_at_io", "app/history_capture/reader.rs::blob",
             "app/store/bindings.rs::save_history_replay"),
    ),
    "I-History-replay": (
        Guard(mutations(".replay_cursor", OPTION_MUTATORS),
              ("app/history_capture/replay.rs::record_ready", "app/history_capture/replay.rs::record_parked")),
        Guard(mutations("state.replay_end", OPTION_MUTATORS), ("app/history_capture/walk.rs::read_tip",)),
        Guard(mutations("interval.replay", OPTION_MUTATORS),
              ("app/store/bindings.rs::save_history_replay", "app/store/bindings.rs::set_history_consent")),
        only(".record_ready(", "app/history_capture/walk.rs::turn"),
        only(".record_parked(", "app/history_capture/walk.rs::park"),
        only("store::save_history_replay(", "app/worker/history_replay.rs::turn"),
        only(".start_history_replay(", CONSENT_WORKER + "apply_history_consent",
             CONSENT_WORKER + "restore_history_consent"),
        only(".step_history_replay(", "app/worker/history_replay.rs::turn_history", "app/worker/drive.rs::turn"),
    ),
    "I-History-wake": (
        only(".next_publish(", "app/worker/history_replay.rs::runnable_publish"),
        only("runnable_publish(", "app/worker/history_replay.rs::runnable_publish",
             exceptions=(("app/worker/history_replay.rs::turn_history", 1),
                         ("app/worker/history_replay.rs::step_history_replay", 1))),
        only("work.publish(", exceptions=(("app/worker/history_replay.rs::step_history_replay", 1),)),
        only(".note_publish_ready(", exceptions=(("app/worker/history_replay.rs::turn_history", 1),)),
        Guard(mutations(".failed_supply", OPTION_MUTATORS),
              ("app/worker/history_replay.rs::supply", "app/worker/history_replay.rs::wake")),
        only("supply_failed_recently(", "app/worker/history_replay.rs::supply_failed_recently",
             "app/worker/history_replay.rs::next_publish"),
    ),
    "I-History-log": (
        only("history_end_line(", "app/hosted/remote.rs::history_end_line",
             "app/hosted/remote.rs::end"),
        only("log.end(", "app/lib.rs::finish_proven_logged", "app/worker/drive.rs::finish_logged"),
        only(".finish_proven_logged(", "app/lib.rs::finish_proven", "app/worker/drive.rs::finish_logged"),
        only("finish_logged(", "app/worker/drive.rs::finish_logged", "app/worker/drive.rs::turn"),
        only("note_history_reply(", "app/hosted/remote.rs::note_history_reply",
             "app/hosted/remote.rs::exchange"),
        only("with_history_log_into(", "app/hosted/remote.rs::with_history_log_into",
             "app/hosted/remote.rs::with_history_log"),
        only("log_history_end("),
        only("history_log_start("),
    ),
    "I-view": (
        Guard(mutations("state.cursor", OPTION_MUTATORS), (FINALISE,)),
        only("state.cursor = None"),
        Guard(mutations(".live_epoch", OPTION_MUTATORS), (FINALISE,)),
        Guard(mutations(".walk_cursor", OPTION_MUTATORS), (INVENTORY,)),
        Guard(mutations("history.listing_cursor", OPTION_MUTATORS), (INVENTORY,)),
        Guard(mutations("state.listing_cursor", OPTION_MUTATORS), (INVENTORY,)),
        Guard(mutations("history.rows", MAP_MUTATORS), (INVENTORY, CONFIRM_HISTORY)),
        Guard(mutations("state.rows", MAP_MUTATORS), (INVENTORY,)),
        Guard(mutations("self.listing_cursor", OPTION_MUTATORS), ("*", "!" + HISTORY_STATE)),
        Guard(mutations("self.rows", MAP_MUTATORS), ("*", "!" + HISTORY_STATE)),
        Guard(mutations(".archive_rows", MAP_MUTATORS),
              (HISTORY + "reconcile_archive_rows", EPOCH + "void_epoch_proofs", CONFIRM_HISTORY)),
        Guard(mutations(".accepted_cursor", OPTION_MUTATORS),
              (INVENTORY, HISTORY + "accept_history_cursor")),
        Guard(mutations(".accepted_epoch", OPTION_MUTATORS),
              (INVENTORY, HISTORY + "accept_history_cursor")),
        only("history.rebuild_view = false", FINALISE),
        only("finish_410_relist"),
        Guard(rust("missing_confirmed"), ("*", "!" + HISTORY + "live_gap_reason")),
    ),
    "I-owed": (
        only("self.relist_owed = None", FINALISE, BLOB_MARKER + "drop_anchor_relist",
             HISTORY_DAMAGE + "drop_damage_relist"),
        only(".drop_anchor_relist(", FETCH_PAGE + "abandon_fetch"),
        only(".drop_damage_relist(", FETCH + "defer_damage_probe", FETCH_PAGE + "abandon_fetch"),
        Guard(rust("self.relist_owed") + r"\s*\.\s*take\s*\(|" + mem_write("self.relist_owed"),
              (FINALISE,)),
        Guard(mutations("self.relist_owed", "get_or_insert|get_or_insert_with|insert|replace"),
              (FINALISE, PAGE_FAULT, HISTORY + "arm_history_gap_relist", HISTORY + "poll_history",
               BLOB_MARKER + "arm_anchor_relist", BLOB_MARKER + "drop_anchor_relist",
               HISTORY_DAMAGE + "drop_damage_relist")),
        Guard(excluding(r"(?!" + rust("self.fetch_forced = true") + r"\s*[;},])(?!" + rust("self.fetch_forced |=") + r")",
                        mutations("self.fetch_forced")), (FINALISE,)),
        only("relist_410_pending"),
        only("take_history_gap_relist"),
        only("use_cached_after_failed_fetch"),
    ),
    "I-pace": (
        only(".page_fails = 0", FETCH_PAGE + "complete_page"),
        Guard(excluding(r"(?!" + rust(".page_fails = 0") + r"\s*[;},])",
                        mutations(".page_fails")), (FETCH_PAGE + "page_fault",)),
        Guard(mutations(".restarts_left"), (FETCH + "take_restart",)),
        only("self.page_retry_after = Some", FETCH_PAGE + "defer_page_retry"),
        Guard(rust("self.page_retry_after") + r"\s*\.\s*(?:get_or_insert|get_or_insert_with|insert|replace)\s*\(",
              (FETCH_PAGE + "defer_page_retry",)),
        only(".relist_paused = true", PAGE_FAULT),
        only(".relist_paused = false", RETRY, STATUS + "event"),
        Guard(assigned_except(".relist_paused", "true", "false"), ()),
        only("paused_410", "app/snapshot.rs::status_parts", "app/worker/cover.rs::waiting_status"),
        only("begin_fetch_attempt"),
        Guard(rust("Fault::NotFound") + r"[^;{}]*?" + rust("=>") +
              r"\s*(?:\{\s*)?" + rust("Ok("), ()),
    ),
    "I-grant": (
        Guard(mutations("self.cursor_relist_at", OPTION_MUTATORS), (PAGE_FAULT,)),
        only(".bulk_grant_owed = true", PAGE_FAULT),
        Guard(excluding(r"(?!" + rust(".bulk_grant_owed = true") + r"\s*[;},])", mutations(".bulk_grant_owed")),
              (STATUS + "take_bulk_grant",)),
        only(".add_day_allowance(", "engine/drive.rs::drive_bounded", "app/lib.rs::finish_proven_logged",
             "app/worker/book_enrollment.rs::enable_book", "app/worker/recovery.rs::admit_recovered_open",
             HARNESS + "::run_staged"),
        only("::add_day_allowance("),
    ),
    "I-durable": (
        only("self.live_save_owed = true", "engine/persist.rs::owe_live_save"),
        only("self.live_save_owed = false", "engine/persist.rs::complete_persist", PUSH + "poll_push"),
        Guard(assigned_except("self.live_save_owed", "true", "false"), ()),
    ),
    "I-unproved": (
        Guard(object_construction("Unknown", "expected"), (POLL + "view_object",),
              ((COMPLETE_GET + "complete_fetch_get", 1), (COMPLETE_GET + "open_fetched", 1),
               (FINALISE, 1))),
        Guard(object_construction("Same", "version"), (POLL + "cached_or_same",),
              ((COMPLETE_GET + "complete_fetch_get", 1), (PRECONDITION + "push_412", 1))),
        Guard(mutations("history.exact_gaps", MAP_MUTATORS), (LIVE_GAPS,)),
        Guard(rust("RemoteObject::Unopenable"), ("*", "!" + GET_LIST + "reconcile_get_version")),
        Guard(r"\buse\b[^;]*\bRemoteObject\s*::\s*(?:\*|\{|\w)|\bRemoteObject\s+as\b|"
              r"\btype\s+\w+\s*(?:<[^>]*>)?\s*=\s*(?:[\w:]*::)?RemoteObject\b", ()),
    ),
    "I-server-door": (
        Guard(rust("Version::new("), ("*", "!hosted/mod.rs::*", "!hosted/objects.rs::*",
                                      "!hosted/errors.rs::*", "!app/hosted/remote.rs::*")),
        only(".judge_write_receipt(", "engine/receipt.rs::judge_remote"),
        only(".states(", "engine/receipt.rs::judge_write_receipt"),
    ),
    "I-blob-door": (
        Guard(rust(".observe_reply("), (), exceptions=((FINISH, 1),)),
        Guard(r"\bfn\s+finish\b[^{]*\{(?:(?!" + rust(".observe_reply(") + r")[\s\S])*?"
              + rust("match (out, done)"), ()),
        Guard(rust("_ =>"), ("*", "!" + BLOB_DOOR + "observe_reply")),
        only(".observe_get_reply(", BLOB_DOOR + "observe_reply"),
        only(".observe_412(", BLOB_DOOR + "observe_reply"),
        only(".observe_page(", BLOB_DOOR + "observe_reply"),
        Guard(r"\bStatement\s*::\s*(?:Contradicts|TwoRows|Gone)\b",
              (BLOB_DOOR + "observe_page", BLOB_PROOF + "observe_get_reply", BLOB_PROOF + "observe_blob")),
        only("::second_row(", BLOB_DOOR + "observe_page", "engine/fetch.rs::take_row"),
        only("PageNegatives"),
    ),
    "I-blob-proof": (
        Guard(mutations(".ledger", MAP_MUTATORS),
              (BLOB_PROOF + "admit_blob_proof", BLOB_PROOF + "observe_blob", BLOB_PROOF + "dispute")),
        Guard(mutations(".said", MAP_MUTATORS),
              (BLOB_PROOF + "admit_blob_proof", BLOB_PROOF + "observe_blob", BLOB_PROOF + "dispute",
               BLOB_PROOF + "observe_fetch_blobs", BLOB_PROOF + "void_blob_statements")),
        Guard(mutations(".anchored"), (BLOB_PROOF + "observe_fetch_blobs", BLOB_PROOF + "void_blob_statements")),
        Guard(mutations(".heard", MAP_MUTATORS),
              (BLOB_PROOF + "admit_blob_proof", BLOB_PROOF + "observe_blob",
               BLOB_PROOF + "void_blob_statements")),
        Guard(mutations(".vouched", MAP_MUTATORS),
              (BLOB_MARKER + "revouch", BLOB_PROOF + "void_blob_statements")),
        Guard(mutations(".marker_seen", MAP_MUTATORS),
              (BLOB_MARKER + "revouch", BLOB_PROOF + "void_blob_statements")),
        Guard(mutations(".vouch_stale"),
              (BLOB_PROOF + "admit_blob_proof", BLOB_PROOF + "observe_blob",
               BLOB_PROOF + "observe_fetch_blobs", BLOB_PROOF + "void_blob_statements",
               BLOB_MARKER + "mark_vouch_stale", BLOB_MARKER + "revouch")),
        Guard(mutations(".anchor_asked"),
              (BLOB_MARKER + "arm_anchor_relist", BLOB_PROOF + "void_blob_statements")),
        only(".revouch(", WRITE_HISTORY + "poll_history_write"),
        only(".arm_anchor_relist(", WRITE_HISTORY + "poll_history_write"),
        only(".archive_marker_of(", WRITE_HISTORY + "history_candidate"),
        only("read_sealed_marker(", "hist/codec.rs::read_sealed_marker", CONFIRM_HISTORY),
        Guard(r"(?<!\bstruct\s)\bArchiveMarker\s*\{",
              ("hist/codec.rs::read_archive_marker", "state/history.rs::parse_head_marker",
               BLOB_MARKER + "archive_marker_of")),
        only(".admit_blob_proof(", "engine/complete/put.rs::confirm_blob_send",
             "engine/complete/blob.rs::complete_verify_blob", "engine/complete/blob.rs::join_blob_412",
             "engine/complete/blob.rs::join_blob", WRITE_HISTORY + "prove_history_blob"),
        only(".observe_blob(", BLOB_DOOR + "observe_page", BLOB_PROOF + "observe_fetch_blobs",
             BLOB_PROOF + "observe_412", BLOB_PROOF + "observe_read", BLOB_PROOF + "observe_get_reply"),
        only(".observe_read(", "engine/complete/blob.rs::complete_verify_blob",
             "engine/complete/blob.rs::join_blob_412", "engine/complete/blob.rs::join_blob"),
        only(".observe_page_blobs("),
        only(".dispute(", BLOB_PROOF + "observe_blob"),
        only("blob_went"),
        only(".observe_fetch_blobs(", GET_LIST + "reconcile_blob_rows"),
        only(".void_blob_statements(", EPOCH + "void_epoch_proofs"),
        only("ByteProof::of_read(", "engine/complete/blob.rs::complete_verify_blob",
             "engine/complete/blob.rs::join_blob_412", "engine/complete/blob.rs::join_blob",
             WRITE_HISTORY + "complete_history_blob_read"),
        only("ByteProof::of_write(", "engine/complete/put.rs::complete_put",
             WRITE_HISTORY + "complete_history_blob", BLOB_PROOF + "echo_proof"),
        only(".echo_proof(", "engine/complete/put.rs::complete_put", WRITE_HISTORY + "complete_history_blob"),
        only(".note_lost_blob_send(", "engine/complete/put.rs::note_lost_blob_commit",
             "engine/history_write/faults.rs::apply_history_fault"),
        Guard(mutations(".lost_sends", MAP_MUTATORS),
              (BLOB_PROOF + "note_lost_blob_send", BLOB_PROOF + "admit_blob_proof")),
        Guard(r"(?<!\bconst\s)\bPROOF_MAX_AGE_MS\b", (BLOB_PROOF + "young",)),
        Guard(r"(?<![\w.])young\s*\(", (BLOB_PROOF + "young", BLOB_PROOF + "fresh",
                                          BLOB_MARKER + "fresh", BLOB_MARKER + "revouch",
                                          BLOB_MARKER + "fresh_head_names")),
        Guard(r"(?<![\w.])fresh\s*\(", (BLOB_PROOF + "fresh", BLOB_PROOF + "blob_proven",
                                          BLOB_PROOF + "ledger_aged", BLOB_MARKER + "fresh",
                                          BLOB_MARKER + "ledger_fresh", BLOB_MARKER + "archive_marker_of",
                                          "app/dir.rs::fresh", "app/dir.rs::load")),
        only(".ledger_aged(", WRITE_HISTORY + "history_blob_recheck_needed"),
        only("verified_blobs"),
        only("checked_blobs"),
        only("note_verified_blob"),
        only("ProofSource"),
        only("saved_proofs"),
        only("admit_archive_marker"),
        only("history_marked_len_fits"),
        only("GetConditional"),
        only("Reply::NotModified"),
        only("conditional_get_request"),
        only("restate_by_304"),
    ),
    "I-epoch": (
        only("self.epoch_held = true", EPOCH + "hold_epoch"),
        only("self.epoch_held = false", RETRY),
        Guard(assigned_except("self.epoch_held", "true", "false"), ()),
        only("self.epoch_reconciling = true", RETRY),
        only("self.epoch_reconciling = false", FINALISE),
        Guard(assigned_except("self.epoch_reconciling", "true", "false"), ()),
        only("self.index.clear(", EPOCH + "void_epoch_proofs"),
        only("self.pointer_bids.clear(", EPOCH + "void_epoch_proofs"),
        only("self.stale_upload = None", FINISH_JUDGED),
        Guard(mutations("self.stale_upload", "insert|replace|take"),
              (EPOCH + "capture_abandoned_upload", FINISH_JUDGED)),
        only(".next_stale_upload_backoff(", FINISH_JUDGED),
        only(".defer_stale_upload(", FINISH_JUDGED),
        Guard(mutations(".stale_upload_retry_at", OPTION_MUTATORS),
              (EPOCH + "capture_abandoned_upload", FINISH_JUDGED,
               EPOCH + "defer_stale_upload", EPOCH + "reset_stale_upload_retry")),
        Guard(mutations(".stale_upload_misses"),
              (EPOCH + "capture_abandoned_upload", FINISH_JUDGED,
               EPOCH + "next_stale_upload_backoff", EPOCH + "reset_stale_upload_retry")),
    ),
    "I-judge-once": (
        only(".finish_remote("),
        Guard(rust("Done::Remote("), (FINISH_JUDGED, FINISH,
                                      "engine/history_write/recovery.rs::complete_reserve_reply")),
        only(".report_remote_charged(", "gov/outcomes.rs::report_judged", "gov/outcomes.rs::report_remote",
             "gov/outcomes.rs::report_remote_result"),
        only(".report_remote_result(", "app/worker/drive.rs::hand_get"),
    ),
    "I-reserve": (
        Guard(any_of(mutations("self.download_headroom", "replace"), mutations("headroom.remaining"),
                     mutations("headroom.until"), mutations("download_headroom.remaining"),
                     mutations("download_headroom.until"), mutations(".exhausted")),
              (ACCOUNT, "gov.rs::at", "gov/account.rs::adopt_usage",
               "gov/account.rs::note_download_exhausted", "gov/account.rs::download_headroom_at")),
        Guard(rust(".note_account_stamped(") + rf"(?={NOTE_ACCOUNT_UNDATED})", ("app/live.rs::run",)),
        Guard(rust(".note_account_stamped(") + rf"(?!{NOTE_ACCOUNT_UNDATED})",
              ("app/hosted/remote.rs::note_fresh_account", "gov/account.rs::note_account")),
        only("::note_account_stamped("),
        only(".note_account_grant(", "gov/session.rs::authenticate", "app/hosted/account_calls.rs::redeem"),
        only("::note_account_grant("),
        only(".note_quota_delete(", "engine/drive.rs::drive_bounded",
             "app/lib.rs::finish_proven_logged", HARNESS + "::run_staged"),
        only("::note_quota_delete("),
        Guard(mutations("self.account_order.latest"), (ACCOUNT,)),
        Guard(mutations("self.account_order.usage_stamp", OPTION_MUTATORS), (ACCOUNT,)),
        Guard(mutations("self.account_order.quota_release", OPTION_MUTATORS),
              ("gov/account.rs::note_quota_delete",)),
        only(".note_account("),
        only("::note_account("),
        only(".report_remote("),
        only("::report_remote("),
    ),
    "I-budget-pause": (
        Guard(rust("budget_until") + r"\s*\[[^\]]*\]" + ASSIGN, ("gov/hold.rs::hold_budget",)),
        only(".note_budget_pause(", CHARGED),
        only("budget_paces(", "gov.rs::budget_paces", FAULT_CLASSIFIER, FINISH_JUDGED),
        only(".paced_by("),
        Guard(mutations(".budget_fallbacks"),
              ("gov/outcomes.rs::budget_fallback", "gov/outcomes.rs::reset_budget_fallbacks")),
        Guard(mutations(".file_hold_misses", MAP_MUTATORS),
              ("engine/budget.rs::file_fallback_ms", "engine/budget.rs::reset_key_misses")),
    ),
    "I-budget-rule": (
        only(".budget_until", "gov/hold.rs::budget_end", "gov/hold.rs::hold_budget"),
        only(".file_holds", "engine/budget.rs::*"),
        only(".budget_waits", "engine/history_write/faults.rs::hold_history_key",
             "engine/history_write/faults.rs::history_budget_hold",
             "engine/history_write/faults.rs::history_budget_wait_ends",
             "engine/history_write/faults.rs::prune_history_budget_waits"),
        only("lane_budget_end(", "gov/admission.rs::lane_budget_end",
             "gov/admission.rs::budget_hold", "gov/admission.rs::timed_pause_reason",
             "gov/admission.rs::wait_until_timed"),
        only("hold_end(", "gov/hold.rs::hold_end", "gov/hold.rs::hold_budget", "engine/budget.rs::hold_file",
             "engine/history_write/faults.rs::hold_history_key", "engine/epoch.rs::defer_stale_upload"),
        only(".judge_file_budget(", "engine/receipt.rs::judge_remote"),
        only("HoldBasis"),
        only("HoldEnd"),
        Guard(rust(".budget_gate("), (), exceptions=((POLL + "poll", 1),)),
        only("admits_upload("),
        only("wait_until_upload("),
        only("large_paused("),
        only("file_held("),
        only("history_op_waits("),
        only("budget_lane("),
        Guard(mutations("self.budget.push_held"), ("engine/budget.rs::wait_on_held_push",
                                                   "engine/budget.rs::forget_held_push")),
        Guard(rust("self.forget_held_push("), (),
              exceptions=(("engine/budget.rs::start_poll", 1), ("engine/complete.rs::finish", 1),
                          ("engine/epoch.rs::finish_judged", 1), (POLL + "abort_round", 1),
                          ("engine/status.rs::event", 1))),
        Guard(rust("self.wait_on_held_push("), (),
              exceptions=(("engine/push.rs::poll_push", 10), ("engine/push.rs::poll_sending", 1),
                          ("engine/push.rs::continue_sending", 2))),
        only("push_head_file_held("),
    ),
    "I-wall-edge": (
        only("SystemTime::now(", "app/worker/doors.rs::wall_now"),
        only("Utc::now(", "app/staging.rs::utc_now"),
        only("WallMillis::from_unix_ms(", "app/worker/doors.rs::wall_now", "app/http/response.rs::parse_date_header",
             DAMAGE_STATE + "schedule", DAMAGE_STATE + "decode_damage_row",
             BLOB_MARKER + "marker_age_ms", BLOB_MARKER + "wall_minus"),
        only("unix_ms", "model.rs::unix_ms", "app/worker/doors.rs::elapsed_clock",
             "app/store.rs::utc_day_string", "app/store.rs::retire_vault", "app/store/bindings.rs::ended_binding",
             "app/open.rs::checkout_day", "app/snapshot.rs::display", "app/snapshot.rs::status_parts",
             "app/worker/drive_status.rs::note_vault_usage", "app/worker/drive_status.rs::build",
             "app/worker/drive_status.rs::deleted_on", "gov/account.rs::adopt_account", "gov/account.rs::adopt_usage", "gov.rs::at",
             "app/hosted/remote.rs::reserve_wait", "app/http/response.rs::budget_wait",
             DAMAGE_STATE + "schedule", DAMAGE_STATE + "encode_damage",
             BLOB_MARKER + "marker_age_ms", BLOB_MARKER + "wall_minus", BLOB_MARKER + "marker_proved_at"),
        only("elapsed_clock(", "app/worker/doors.rs::elapsed_clock", "app/worker.rs::production",
             "app/account.rs::production", "app/staging.rs::elapsed_now", "app/http.rs::Http::new"),
        only("wall_clock(", "app/worker/doors.rs::wall_clock", "app/worker.rs::production",
             "app/account.rs::production", "app/http.rs::Http::new",
             "commands/sync.rs::sync_most_synced"),
        only("wall_now(", "app/worker/doors.rs::wall_now", "app/worker/doors.rs::elapsed_clock",
             "app/worker/drive_clock.rs::*", "app/worker/book_enrollment.rs::claim_vault",
             "app/worker/books.rs::ensure_ctx", "app/worker/books.rs::vault_gone",
             "app/worker/drive_status.rs::build", "app/worker/history_consent.rs::bind_book"),
        only("unix_secs(", "model.rs::unix_secs", "engine/plan_hook.rs::maybe_plan"),
        only("utc_day(", "model.rs::utc_day", "state/activity.rs::activity_day",
             "gov/calendar.rs::request_day", "gov/calendar.rs::download_day"),
        only("elapsed_until(", "model.rs::elapsed_until", "gov/calendar.rs::request_midnight_due",
             DAMAGE_STATE + "restore_deadline"),
        only("clock_gettime(", "app/worker/doors.rs::elapsed_count_ms"),
        only("Local::now("),
        only("system_clock("),
        only("steady_clock("),
        only("answer_clock"),
        only("AnswerClock"),
        only("convert_until("),
        only("server_offset"),
    ),
    "I-hold": (
        Guard(mutations("self.thinning_until", OPTION_MUTATORS), (EPOCH + "hold_for_thinning", FINALISE, RETRY)),
        Guard(mutations("history_read.io_retry_at", OPTION_MUTATORS),
              (HISTORY + "defer_history_io", HISTORY + "reset_history_io_wait")),
        Guard(mutations("history_read.io_delay", OPTION_MUTATORS),
              (HISTORY + "defer_history_io", HISTORY + "reset_history_io_wait")),
        only("Step::Wait(None)", POLL + "next_wake",
             exceptions=((POLL + "poll_step", 1), (POLL + "poll_idle", 1))),
    ),
    "L35 receipts": (
        Guard(mutations("state.applying", MAP_MUTATORS),
              (LOCAL_APPLY + "complete_apply", LOCAL_APPLY + "abort_apply_and_rescan",
               LOCAL_APPLY + "clear_writer_moved_placements",
               LOCAL_APPLY + "retire_placement_on_adopt",
               PLAN_HOOK + "post_plan",
               COMPLETE_CONFIRM + "retire_confirmed_placement")),
        only("placement_confirmed(", "plan/applying.rs::placement_confirmed",
             "plan/applying.rs::obsolete", LOCAL_APPLY + "retire_placement_on_adopt",
             COMPLETE_CONFIRM + "retire_confirmed_placement"),
        only("read_applying(", "state.rs::parse_with_migration_stats", "state.rs::read_applying"),
    ),
    "E6 floors": (
        Guard(mutations(".floors", MAP_MUTATORS), ("state/history.rs::observe",)),
        Guard(r"\b(?:history|state)\s*\.\s*observe\s*\(|\bHistoryState\s*::\s*observe\b",
              (HISTORY + "observe_live", HISTORY_WALK + "finish_history_head")),
    ),
    "I-history-damage": (
        Guard(mutations(".blocked", MAP_MUTATORS),
              (HISTORY_DAMAGE + "restore_damage", HISTORY_DAMAGE + "reset_history_damage",
               HISTORY_DAMAGE + "suspend_history_damage", HISTORY_DAMAGE + "record_history_damage")),
        Guard(mutations(".damaged_backoff", MAP_MUTATORS),
              (HISTORY_DAMAGE + "restore_damage", HISTORY_DAMAGE + "reset_history_damage",
               HISTORY_DAMAGE + "retain_history_damage", HISTORY_DAMAGE + "clear_history_damage",
               HISTORY_DAMAGE + "park_damage_for_update", HISTORY_DAMAGE + "record_history_damage")),
        Guard(mutations(".acknowledged_gaps", MAP_MUTATORS),
              (HISTORY_DAMAGE + "restore_damage", HISTORY_DAMAGE + "retain_history_damage",
               HISTORY_DAMAGE + "clear_history_damage", HISTORY_DAMAGE + "commit_acknowledged_gaps")),
        only(".commit_acknowledged_gaps(", WRITE_HISTORY + "stage_history",
             "engine/history_write/recovery.rs::record_history_publication"),
        only(".restore_deadline(", HISTORY_DAMAGE + "anchor_history_damage"),
    ),
    "E6 head-coverage": (
        Guard(mutations("self.state.provisional"), (PLAN_HOOK + "maybe_plan", PLAN_HOOK + "post_plan")),
        Guard(mutations("history_read.authority_waiting"),
              (HISTORY + "defer_history_plan", HISTORY + "finish_history_release")),
    ),
    "E6 older-consent": (
        only("self.older_consent.insert(", STATUS + "answer"),
        only("self.older_consent.remove(", PUSH_FLOORS + "void_older_consent"),
        only("self.older_consent.retain(", PUSH_FLOORS + "prune_older_consent"),
        Guard(mutations("self.older_consent", "|".join(
            m for m in MAP_MUTATORS.split("|") if m not in {"insert", "remove", "retain"})), ()),
    ),
    "E6 doubt Reupload": (
        Guard(mutations("self.doubts", MAP_MUTATORS),
              (COMPLETE_VIEW + "date_doubts", COMPLETE_VIEW + "date_older_own_versions",
               COMPLETE_CONFIRM + "clear_doubt")),
        Guard(mutations("self.doubt_checked", MAP_MUTATORS), (COMPLETE_CONFIRM + "clear_doubt",),
              ((GET_LIST + "build_get_list", 3),)),
        Guard(rust("doubt_checked") + r"[^;]{0,240}?" + rust("saturating_add(60_000)"),
              (DOUBT_CHECK, POLL + "next_wake")),
        only("over_served_reason"),
    ),
    "I-export": (
        only(".settled(", "app/local.rs::exec"),
        only(".sync_scan(", SCAN + "Project::sync_scan"),
        only(".held_while_refused(", "app/local.rs::exec"),
        only(".exec_unsettled(", "app/local.rs::exec"),
        only(".sync_scan_cached(", "app/local.rs::exec_unsettled", SCAN + "Shared::sync_scan"),
        only(".sync_read(", "app/local.rs::exec_unsettled", APPLY + "Project::sync_read",
             APPLY + "stage_first_sync"),
        only(".sync_apply(", "app/local.rs::exec_unsettled"),
    ),
    "I-live-tree": (
        only(".moves.begin(", "core/project/disk_io.rs::rename", "core/project/disk_io.rs::remove_dir",
             APPLY + "rename_new"),
        Guard(FS_RENAME, (
            "core/fs.rs::*", "core/fs.rs::FsInstall<'_, F>::try_rename",
            "core/fs.rs::FsInstall<'_, F>::recheck_and_rename",
            "core/project/disk_io.rs::rename", APPLY + "rename_new",
            APPLY + "apply_large_write",
            "core/git.rs::pack", "core/git.rs::move_from_project", "core/ai/settings.rs::load",
            "app/dir.rs::save", "app/dir.rs::commit", "app/dir.rs::acquire",
            "app/store.rs::retire_vault", "app/store/recovery.rs::read_recovery_for_write",
            "app/store/recovery.rs::recovery_move",
        )),
    ),
    "I-refuse": (
        Guard(rust(".refused") + r"\s*\.\s*store\s*\(", ("core/project/settle.rs::Settler::settle",)),
        only("syncapply::withhold(", SETTLE + "withheld_view", SETTLE + "held_scan"),
        only("held_entry(", SCAN + "held_entry", SCAN + "sync_scan_cached", SCAN + "held_listing",
             SCAN + "withhold"),
        only(".held_listing(", SETTLE + "held_scan"),
    ),
    "I-capture": (
        only("settled()", "core/git.rs::commit_once"),
        only(".settle()", "core/project/history.rs::commit_with", "core/project/mod.rs::drop",
             SETTLE + "settled", SETTLE + "Shared::settle",
             "app/worker/book_enrollment.rs::enable_book"),
    ),
    "I-whole": (
        Guard(r"\bfs\s*\.\s*append\s*\(", ("core/fs.rs::*",)),
    ),
    "I-order": (
        only("sync_dir(", "core/fs.rs::*", "core/fs.rs::StdFs::write_secret", SETTLE + "*", "core/project/conflicts.rs::sync_copy_dirs",
             "core/project/conflicts/resolve.rs::sync_directory", APPLY + "stage_first_sync",
             APPLY + "clean_first_sync_stage", APPLY + "apply_large_write",
             "app/store/durable.rs::write_confirmed", "app/store/recovery.rs::*",
             "app/worker/history_consent.rs::close_file",
             "core/project/disk_io.rs::mkdir_durable", "core/project/mod.rs::anchor_new_root",
             "app/worker/book_enrollment.rs::flush_new_chain",
             "core/ai/view.rs::*"),
    ),
    "I-activity": (
        only(".note_transfer(", ACTIVITY + "count_upload", ACTIVITY + "count_downloads"),
        only(".count_upload(", COMPLETE_CONFIRM + "store_entry"),
        only(".count_downloads(", FINISH),
        Guard(rust(".activity"), (ACTIVITY + "*", "state.rs::parse_with_migration_stats",
                                  "state/encode.rs::to_json", "engine/init.rs::new",
                                  "engine/harness.rs::transfers",
                                  "app/worker/books.rs::open_vault", "app/store.rs::read_activity",
                                  "app/store.rs::write_vault_state",
                                  "app/most_synced.rs::*")),
    ),
    "E6 write stop": (
        only("WriteStop::ClockExhausted", STATUS + "status", "app/snapshot.rs::SyncWriteStop::from_engine"),
        Guard(mutations("state.lamport"), ("engine/init.rs::new", COMPLETE_CONFIRM + "absorb",
              HISTORY_WALK + "lift_history_clock", PUSH_SEAL + "seal_pointer_inner")),
    ),
    "I-protocol-boundary": (
        Guard(
            r"\bcrate\s*::\s*(?:vault|meta|plan|state|local|sched)\b"
            r"|\bcrate\s*::\s*\{[^}]*\b(?:vault|meta|plan|state|local|sched)\b"
            r"|\bsuper\s*::\s*super\s*::\s*(?:vault|meta|plan|state|local|sched)\b",
            ("*", "!remote.rs::*", "!remote/*", "!hosted/*", "!gov.rs::*", "!gov/*"),
        ),
        only("Sealed::seal(", "vault.rs::seal_with"),
        Guard(r"#\s*\[\s*derive\s*\([^)]*\bDebug\b", ("*", "!crypto/sealed.rs::*")),
    ),
}

NON_CODE = re.compile(
    r'//[^\n]*|/\*|\b(?:b|c)?r(?P<hashes>\#*)"'
    r'|"(?:\\[\s\S]|[^"\\])*"'
    r"|'(?:\\(?:u\{[0-9a-fA-F_]+\}|x[0-9a-fA-F]{2}|.)|[^'\\\n])'"
)
COMMENT_DELIMITER = re.compile(r"/\*|\*/")
DELIMITER = re.compile(r"[{}()\[\]]")
TEST_ATTR = re.compile(rust("#[cfg(test)]"))
ATTRIBUTE = re.compile(r"#\s*!?\s*\[")
FUNCTION = re.compile(r"\bfn\s+(\w+)\s*[<(]")
ITEM_BLOCK = re.compile(
    r"(?:pub(?:\s*\([^)]*\))?\s+)?(?:(?:const|unsafe|async|default)\s+)*"
    r"(?:\b(?:fn|impl|mod|struct|enum|union|trait)\b|[\w:]+\s*!\s*(?=\{)|(?=\{))"
)
SIGNATURE_END = re.compile(r"[{(;\[]")
IMPL = re.compile(r"^ *(?:unsafe\s+)?impl\b(?:\s*<(?:[^<>]|<(?:[^<>]|<[^<>]*>)*>)*>)?\s+"
                  r"([^{;]+?)(?:\s+where\b[^{;]*)?\s*\{", re.M)

def blank(text):
    return re.sub(r"[^\n]", " ", text)

def mask_literals_and_comments(source):
    pieces = []
    pos = 0
    while match := NON_CODE.search(source, pos):
        start, end = match.span()
        pieces.append(source[pos:start])
        token = match[0]
        if token == "/*":
            depth = 1
            while depth:
                delimiter = COMMENT_DELIMITER.search(source, end)
                if delimiter is None:
                    raise ValueError("unterminated block comment")
                depth += 1 if delimiter[0] == "/*" else -1
                end = delimiter.end()
        elif match["hashes"] is not None:
            closing = '"' + match["hashes"]
            end = source.index(closing, end) + len(closing)
        masked = blank(source[start:end])
        pieces.append(masked if token.startswith(("//", "/*")) else "@" + masked[1:])
        pos = end
    pieces.append(source[pos:])
    return "".join(pieces)

def delimiter_ends(code):
    stack = []
    ends = {}
    for match in DELIMITER.finditer(code):
        if match[0] in "{([":
            stack.append(match)
        else:
            if not stack or {"}": "{", ")": "(", "]": "["}[match[0]] != stack[-1][0]:
                raise ValueError(f"unbalanced delimiter at line {line_at(code, match.start())}")
            ends[stack.pop().start()] = match.end()
    if stack:
        raise ValueError(f"unclosed delimiter at line {line_at(code, stack[-1].start())}")
    return ends

def line_at(source, offset):
    return source.count("\n", 0, offset) + 1

def after_attributes(code, ends, offset):
    while True:
        offset = re.compile(r"\s*").match(code, offset).end()
        attr = ATTRIBUTE.match(code, offset)
        if not attr:
            return offset
        offset = ends[attr.end() - 1]

def test_item_end(code, ends, pos):
    is_item = ITEM_BLOCK.match(code, pos) is not None
    delimiter = re.compile(r"[{(\[;,})\]]")
    while match := delimiter.search(code, pos):
        if match[0] in "})]":
            return match.start()
        if match[0] == ";" or (match[0] == "," and not is_item):
            return match.end()
        if match[0] == ",":
            pos = match.end()
            continue
        pos = ends[match.start()]
        if match[0] == "{" and is_item:
            return pos
    raise ValueError(f"unterminated test item at line {line_at(code, pos)}")

def production(code, ends):
    pieces = []
    excluded_lines = set()
    pos = 0
    for attr in TEST_ATTR.finditer(code):
        if attr.start() < pos:
            continue
        start = attr.start()
        end = test_item_end(code, ends, after_attributes(code, ends, attr.end()))
        pieces += [code[pos:start], blank(code[start:end])]
        for line in range(line_at(code, start), line_at(code, end) + 1):
            excluded_lines.add(line)
        pos = end
    pieces.append(code[pos:])
    return "".join(pieces), excluded_lines

def function_ranges(code, ends):
    for match in FUNCTION.finditer(code):
        pos = match.end() - 1
        while end := SIGNATURE_END.search(code, pos):
            if end[0] == ";":
                break
            if end[0] == "{":
                yield match[1], match.start(), ends[end.start()]
                break
            pos = ends[end.start()]

def own_functions(code, ends):
    functions = list(function_ranges(code, ends))
    counts = Counter(name for name, _, _ in functions)
    impls = [
        (" ".join(match[1].split()).rsplit(" for ", 1)[-1], match.end(), ends[match.end() - 1])
        for match in IMPL.finditer(code)
    ]
    for name, start, end in functions:
        if counts[name] > 1:
            for impl, body_start, body_end in reversed(impls):
                if body_start <= start < body_end:
                    name = f"{impl}::{name}"
                    break
        yield name, start, end

@dataclass
class Source:
    path: Path
    label: str
    raw: str
    code: str
    lines: int
    functions: list[tuple[str, int, int]]
    ends: dict[int, int]
    words: frozenset[str] = frozenset()

    def owner_at(self, offset):
        for name, start, end in reversed(self.functions):
            if start <= offset < end:
                return f"{self.label}::{name}"
        return f"{self.label}::<outside a function>"

    def report(self, offset):
        return f"{self.path}:{line_at(self.raw, offset)}"

def read_sources():
    roots = (ENGINE, CRYPTO, APP, *CHECKPOINT_SOURCES, *BARRIER_SOURCES)
    paths = []
    for root_path in roots:
        found = [
            name for name in subprocess.check_output(
                ["git", "ls-files", "-z", "--cached", "--others", "--exclude-standard", "--", str(root_path)],
                cwd=ROOT,
            ).decode().split("\0")
            if name and Path(name).suffix == ".rs" and (ROOT / name).is_file()
        ]
        if not found:
            raise RuntimeError(f"sync legibility root matched zero .rs files: {root_path}")
        paths.extend(found)
    for name in sorted(set(paths)):
        path = Path(name)
        root, prefix = next(
            (root, prefix) for root, prefix in (
                (ENGINE, ""),
                (CRYPTO, "crypto/"),
                (APP, "app/"),
                (CORE, "core/"),
                (AI, "core/ai/"),
                (COMMANDS, "commands/"),
            )
            if path.is_relative_to(root)
        )
        relative = path.relative_to(root)
        if "hosted_fake" in relative.parts or any(
            "tests" in part.split("_")
            for part in relative.with_suffix("").parts
        ):
            continue
        label = prefix + relative.as_posix()
        if label in {"crypto/unicode_tables.rs", "engine/scenarios.rs"}:
            continue
        raw = (ROOT / path).read_text()
        code = mask_literals_and_comments(raw)
        code, excluded = production(code, delimiter_ends(code))
        ends = delimiter_ends(code)
        size_code = code
        for attribute in ATTRIBUTE.finditer(code):
            end = ends[attribute.end() - 1]
            if re.search(CLIPPY_LINTS, code[attribute.start():end]):
                excluded.update(range(line_at(code, attribute.start()), line_at(code, end) + 1))
                size_code = size_code[:attribute.start()] + blank(code[attribute.start():end]) + size_code[end:]
        count = sum(
            line not in excluded or bool(text.strip())
            for line, text in enumerate(size_code.splitlines(), 1)
        )
        yield Source(path, label,
                     raw, code, count, list(own_functions(code, ends)), ends,
                     frozenset(re.findall(r"\w+", code)))

def check_guards(sources, *, prefilter=True):
    failures = []
    guard_sources = [source for source in sources if not source.label.startswith("sim/")]
    owners = {
        f"{source.label}::{name}"
        for source in guard_sources
        for name, _, _ in source.functions
    } | {f"{source.label}::*" for source in guard_sources} | {
        f"{source.label.split('/', 1)[0]}/*" for source in guard_sources if "/" in source.label
    }
    for invariant, guards in REGISTRY.items():
        for guard in guards:
            configured = {owner.lstrip("!") for owner in guard.owners} - {"*"}
            for owner in sorted(configured - owners):
                failures.append(f"{invariant}: unknown guard owner {owner}")
            exceptions = dict(guard.exceptions)
            counts = Counter()
            pattern = re.compile(guard.pattern)
            for source in guard_sources:
                if (source.label.startswith(OUTSIDE_SYNC) and invariant not in CORE_INVARIANTS
                        and source.label not in OUTSIDE_FOR.get(invariant, ())):
                    continue
                if prefilter and guard.required_word_sets:
                    if not any(req <= source.words for req in guard.required_word_sets):
                        continue
                for match in pattern.finditer(source.code):
                    if match.groupdict().get("skip") is not None:
                        continue
                    owner = source.owner_at(match.start())
                    if guard.owns(owner):
                        continue
                    counts[owner] += 1
                    if counts[owner] > exceptions.get(owner, 0):
                        excerpt = " ".join(match[0].split())[:96]
                        failures.append(f"{source.report(match.start())}: {invariant}: "
                                        f"{excerpt} outside its owner ({owner})")
            for owner, ceiling in exceptions.items():
                if counts[owner] < ceiling:
                    failures.append(f"{invariant}: reduce the exception for {owner} "
                                    f"from {ceiling} to {counts[owner]} ({guard.pattern})")
    return failures

def check_lengths(sources):
    actual = {source.label: source.lines for source in sources
              if source.label != HARNESS and not source.label.startswith(OUTSIDE_SYNC)
              and source.lines > FILE_CAP}
    return compare_counts("file length (production lines)", FILE_CEILINGS, actual, floor=FILE_CAP)

def compare_counts(label, expected, actual, floor=0):
    return [
        f"{label}: {key!r} has {actual.get(key, floor)}, "
        f"ratchet has {expected.get(key, floor)}"
        for key in sorted(actual.keys() | expected.keys())
        if actual.get(key, floor) != expected.get(key, floor)
    ]

def check_clippy(sources):
    counts = Counter()
    failures = []
    for source in sources:
        for attr in ATTRIBUTE.finditer(source.code):
            end = source.ends[attr.end() - 1]
            code = source.code[attr.start():end]
            if re.search(CLIPPY_GROUPS, code):
                failures.append(f"{source.report(attr.start())}: a lint group or `warnings` allow "
                                "hides the sync Clippy lints; allow the lint by name")
            lints = re.findall(CLIPPY_LINTS, code)
            if not lints:
                continue
            raw = source.raw[attr.start():end]
            if raw == CLIPPY_LEVEL and source.path in CLIPPY_ROOTS:
                continue
            following = after_attributes(source.code, source.ends, end)
            function = FUNCTION.search(source.code, following)
            if (not re.match(r"#\[\s*allow\(", raw)
                    or not re.search(r'reason\s*=\s*"legibility ratchet: [^"]+"', raw)
                    or not function
                    or re.search(r"[;{}]", source.code[following:function.start()])):
                failures.append(f"{source.report(attr.start())}: use a per-function "
                                'allow with reason = "legibility ratchet: …"')
                continue
            owner = source.owner_at(function.start())
            function_name = owner.removeprefix(f"{source.label}::")
            for lint in lints:
                counts[source.label, function_name, lint] += 1
    by_path = {source.path: source for source in sources}
    for path in CLIPPY_ROOTS:
        source = by_path.get(path)
        raw = source.raw if source else (ROOT / path).read_text()
        offset = raw.find(CLIPPY_LEVEL)
        if offset < 0 or not source or source.code[offset:offset + len(CLIPPY_LEVEL)] != CLIPPY_LEVEL:
            failures.append(f"{path}: keep the sync Clippy lints enabled")
    for manifest in CLIPPY_MANIFESTS:
        folder = manifest
        while folder != Path("."):
            for name in ("clippy.toml", ".clippy.toml"):
                if (ROOT / folder / name).exists():
                    failures.append(f"{folder / name}: overrides the root clippy.toml for {manifest}")
            folder = folder.parent
    if (ROOT / ".clippy.toml").exists():
        failures.append(".clippy.toml: keep the thresholds in clippy.toml alone")
    config = (ROOT / "clippy.toml").read_text()
    for threshold in ("too-many-lines-threshold = 150", "cognitive-complexity-threshold = 25"):
        if threshold not in config.splitlines():
            failures.append(f"clippy.toml: expected {threshold}")
    return failures + compare_counts("Clippy allowances", CLIPPY_ALLOWANCES, counts)

def check_docs():
    ids = set(re.findall(r"^- `(I-[\w-]+|L35 [^`\n]+|E6 [^`\n]+)`[.:]",
                         (ROOT / ENGINE_MAP).read_text(), re.M))
    undocumented = REGISTRY.keys() - ids
    unregistered = ids - REGISTRY.keys()
    return (
        compare_counts("missing map ID", dict.fromkeys(UNDOCUMENTED, 1),
                       dict.fromkeys(undocumented, 1))
        + compare_counts("unregistered map ID", dict.fromkeys(UNREGISTERED, 1),
                         dict.fromkeys(unregistered, 1))
    )

def check_oracle_excuses():
    failures = []
    registry = json.loads((ROOT / ORACLE_EXCUSES_REGISTRY).read_text())
    doc_ids = set(re.findall(r"(?m)^### (S\d+)\b", (ROOT / ORACLE_EXCUSES_DOC).read_text()))
    reg_ids = set(registry.keys())
    for sid in sorted(doc_ids - reg_ids):
        failures.append(f"oracle excuse {sid} in {ORACLE_EXCUSES_DOC} is missing from {ORACLE_EXCUSES_REGISTRY}")
    for sid in sorted(reg_ids - doc_ids):
        failures.append(f"oracle excuse {sid} in {ORACLE_EXCUSES_REGISTRY} is missing from {ORACLE_EXCUSES_DOC}")

    oracle_root = ROOT / ENGINE / "sim"
    all_test_fns = set()
    all_items = set()
    oracle_source_ids = set()
    for path in sorted((ROOT / ENGINE).rglob("*.rs")):
        text = path.read_text()
        for match in re.finditer(r"#\[test\]\s*(?:#\[[^\]]*\]\s*)*fn\s+(\w+)\b", text):
            all_test_fns.add(match[1])
        if path == oracle_root / "oracle.rs" or path.is_relative_to(oracle_root / "oracle"):
            oracle_source_ids.update(re.findall(r"\b(S\d{2,3})\b", text))
        if path.is_relative_to(oracle_root):
            all_items.update(re.findall(r"\b(?:fn|struct|enum|const|static|type)\s+(\w+)\b", text))
            all_items.update(re.findall(r"\bpub\s+(\w+)\s*:", text))

    for sid in sorted(oracle_source_ids - reg_ids):
        failures.append(f"oracle source cites unregistered excuse {sid}")

    valid_statuses = {"live", "retired", "superseded", "rationale", "non-excuse", "no-excuse"}
    for sid, entry in sorted(registry.items()):
        if not re.fullmatch(r"S\d+", sid):
            failures.append(f"oracle excuse {sid!r}: malformed S-id key in {ORACLE_EXCUSES_REGISTRY}")
            continue
        status = entry.get("status")
        if status not in valid_statuses:
            failures.append(f"oracle excuse {sid}: unknown status {status!r}")
        oracle_syms = entry.get("oracle_symbols", [])
        pins = entry.get("pins", [])
        if status == "live":
            if not oracle_syms:
                failures.append(f"oracle excuse {sid} is live but lists no oracle_symbols")
            if not pins:
                failures.append(f"oracle excuse {sid} is live but lists no pins")
        for sym in oracle_syms:
            base = sym.split("::")[-1]
            if base not in all_items:
                failures.append(f"oracle excuse {sid}: unknown oracle symbol {sym}")
        for pin in pins:
            if pin not in all_test_fns:
                failures.append(f"oracle excuse {sid}: unknown pin test {pin}")
    return failures

def _make_synthetic_source(label: str, raw: str) -> Source:
    code = mask_literals_and_comments(raw)
    code, _ = production(code, delimiter_ends(code))
    ends = delimiter_ends(code)
    return Source(
        Path(f"synthetic/{label}"),
        label,
        raw,
        code,
        len(raw.splitlines()),
        list(own_functions(code, ends)),
        ends,
        frozenset(re.findall(r"\w+", code)),
    )


def _synthetic_violation_sources() -> list[Source]:
    return [
        _make_synthetic_source("engine/synth_only.rs", """
fn rogue_calls(x: &mut Foo) {
    let _ = parse_vaults(x);
    x.remember_project(1);
    let _ = SystemTime::now();
}
"""),
        _make_synthetic_source("engine/synth_mutations.rs", """
fn rogue_writes(&mut self, history: &mut Hist, headroom: &mut Headroom) {
    self.relist_paused = maybe();
    self.live_save_owed = other();
    self.fetch_forced = false;
    self.page_fails = 2;
    self.bulk_grant_owed = false;
    std::mem::take(&mut self.staged_counter);
    core::mem::replace(&mut history.outbox, None);
    headroom.remaining = 0;
    self.download_headroom.replace(1);
    self.exhausted = true;
}
"""),
        _make_synthetic_source("engine/synth_object.rs", """
fn rogue_objects(op: RemoteOp, obj: RemoteObject) {
    let _ = matches!(obj, RemoteObject::Unknown { expected: _ });
    let _a = RemoteOp::HistoryAppend { epoch: 1 };
    let _b = RemoteObject::Unknown { expected: 2 };
}
"""),
        _make_synthetic_source("engine/synth_split_tokens.rs", """
fn rogue_multiline(&mut self) {
    self
        .epoch_held
        =
        other();
    let _ = std::mem::swap(
        &mut self
            .stale_upload,
        &mut None,
    );
}
"""),
        _make_synthetic_source("core/synth_core.rs", """
fn rogue_core(fs: &mut Fs) {
    fs.rename("a", "b");
    fs.append("a", b"x");
}
"""),
    ]


def verify_prefilter_equivalence(*, include_repo: bool = True) -> int:
    for invariant, guards in REGISTRY.items():
        for guard in guards:
            for req in guard.required_word_sets:
                if not req:
                    print(f"FAIL  prefilter invariant ({invariant}: empty required word set)")
                    return 1
                for word in req:
                    if not word.isidentifier() or f"\\b{word}\\b" not in guard.pattern:
                        print(f"FAIL  prefilter invariant ({invariant}: word {word!r} not word-bounded in pattern)")
                        return 1
    synth = _synthetic_violation_sources()
    filtered_synth = check_guards(synth, prefilter=True)
    unfiltered_synth = check_guards(synth, prefilter=False)
    if filtered_synth != unfiltered_synth:
        print("FAIL  prefilter equivalence (synthetic fixtures differ)")
        return 1
    violation_lines = [f for f in filtered_synth if "outside its owner" in f]
    if len(violation_lines) < 12:
        print(f"FAIL  prefilter equivalence (expected >=12 synthetic violations, got {len(violation_lines)})")
        return 1
    print(f"ok  prefilter equivalence (synthetic: {len(violation_lines)} violations matched identically)")
    if include_repo:
        sources = list(read_sources())
        combined = sources + synth
        filtered = check_guards(combined, prefilter=True)
        unfiltered = check_guards(combined, prefilter=False)
        if filtered != unfiltered:
            print("FAIL  prefilter equivalence (repo + synthetic differ)")
            return 1
        print(f"ok  prefilter equivalence (full repo + synthetic: {len(filtered)} findings matched identically)")
    return 0


def main():
    if len(sys.argv) == 2 and sys.argv[1] == "--self-test":
        return verify_prefilter_equivalence(include_repo=True)
    if len(sys.argv) == 2 and sys.argv[1] == "--self-test-synthetic":
        return verify_prefilter_equivalence(include_repo=False)
    sources = list(read_sources())
    failed = False
    for name, check in (
        ("choke-point registry", lambda: check_guards(sources)),
        ("file lengths", lambda: check_lengths(sources)),
        ("Clippy allowances", lambda: check_clippy(sources)),
        ("engine map IDs", check_docs),
        ("oracle excuse registry", check_oracle_excuses),
    ):
        failures = check()
        failed |= bool(failures)
        print(f"{'FAIL' if failures else 'ok'}  {name}")
        for failure in failures:
            print(f"  {failure}")
    return int(failed)

if __name__ == "__main__":
    sys.exit(main())
