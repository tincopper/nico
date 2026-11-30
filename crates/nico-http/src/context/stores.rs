//! The process-level stores a request carries: the token-budget table and the affinity table.
//!
//! Both are cloned from the state handle at `begin` and held for the request's lifetime, so a
//! reload cannot change the store a request reads mid-flight — the same guarantee the snapshot
//! Arc gives.

use std::sync::Arc;

use super::HttpContext;
use crate::{
    affinity::AffinityTable,
    quota::{BudgetStore, UnavailablePolicy},
};

impl HttpContext {
    /// Records the process-level token-budget facts this request checks and charges against:
    /// the table and the failure policy the deployment stated for it.
    pub(crate) fn set_budget_store(
        &mut self,
        store: Arc<dyn BudgetStore>,
        policy: UnavailablePolicy,
    ) {
        self.budgets = Some(store);
        self.budget_policy = policy;
    }

    /// Returns the table this request charges, when the process has one.
    pub(crate) fn budget_store(&self) -> Option<&dyn BudgetStore> {
        self.budgets.as_deref()
    }

    /// Returns what this request is answered when the budget store cannot confirm an admission.
    pub(crate) fn budget_policy(&self) -> UnavailablePolicy {
        self.budget_policy
    }

    /// Records the process-level affinity table this request may consult and bind through.
    pub(crate) fn set_affinity_table(&mut self, table: Arc<dyn AffinityTable>) {
        self.affinity = Some(table);
    }

    /// Returns the table this request's sticky bindings live in, when the process has one.
    pub(crate) fn affinity_table(&self) -> Option<&dyn AffinityTable> {
        self.affinity.as_deref()
    }
}
