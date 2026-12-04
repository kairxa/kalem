use super::Governor;
use crate::hosted::BudgetScope;
use crate::model::Millis;

#[must_use]
pub(crate) fn hold_end(now: Millis, wait: u64) -> Millis {
    Millis::from_u64(now.as_u64().saturating_add(wait))
}

#[must_use]
pub(crate) fn standing(hold: Option<Millis>, now: Millis) -> Option<Millis> {
    hold.filter(|end| *end > now)
}

impl Governor {
    pub(super) fn budget_end(&self, i: usize, now: Millis) -> Option<Millis> {
        standing(self.budget_until[i], now)
    }

    pub(super) fn hold_budget(&mut self, now: Millis, scope: BudgetScope, wait: u64) {
        let Some(i) = Self::budget_index(scope) else {
            return;
        };
        let hold = hold_end(now, wait);
        if self.budget_until[i].is_none_or(|held| hold > held) {
            self.budget_until[i] = Some(hold);
        }
    }
}
