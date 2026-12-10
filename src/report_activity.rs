//! Durable report activity and stable historical pages for independent local readers.

use crate::*;
use serde::{Deserialize, Serialize};
use std::io;

/// One persisted declaration change, committed atomically with its report.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct ReportActivity {
    /// Monotonic workspace-local activity order, independent of start order.
    pub sequence: u64,
    /// State before this declaration; absent only for the original start.
    pub previous_status: Option<ReportStatus>,
    /// State after this declaration.
    pub status: ReportStatus,
}

/// A historical page and new activity observed under the same workspace lock.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ReportLivePage {
    /// Page as of the requested reading cursor, or current page when following.
    pub page: ReportPage,
    /// Latest durable activity observed in this workspace.
    pub activity_cursor: u64,
    /// Matching declarations since the reading cursor, including departures from a status filter.
    pub new_activity: usize,
    /// Current matching report with the most recent declaration, for explicit following.
    pub latest_report_id: Option<ReportId>,
}

impl AgentReport {
    pub(crate) fn validate_activity(&self) -> io::Result<()> {
        let mut previous_sequence = 0;
        let mut previous_status = None;
        for event in &self.activity {
            if event.sequence <= previous_sequence || event.previous_status != previous_status {
                return Err(io::Error::new(
                    io::ErrorKind::InvalidData,
                    "invalid report activity chain",
                ));
            }
            if previous_status.is_none() && event.status != ReportStatus::Pending {
                return Err(io::Error::new(
                    io::ErrorKind::InvalidData,
                    "report activity must begin Pending",
                ));
            }
            previous_sequence = event.sequence;
            previous_status = Some(event.status);
        }
        if previous_status != Some(self.status) || previous_sequence != self.activity_sequence {
            return Err(io::Error::new(
                io::ErrorKind::InvalidData,
                "report activity does not match effective declaration",
            ));
        }
        Ok(())
    }
}
