# Traceability Matrix

Step 3 of the project (3.4.1) asks us to trace every requirement to its design, its code and its test cases. This table is filled in as we go: whoever implements or tests a requirement updates its row in the same pull request.

- **Use case / feature:** from the Trace column in [`REQUIREMENTS.md`](./REQUIREMENTS.md).
- **Design:** the control class from report Section 8.1, with methods from the class diagram where they already exist ([`uml/img/class-diagram.svg`](./uml/img/class-diagram.svg)).
- **Screen:** the boundary screen from Section 4.1 (`—` = runs without a screen, e.g. a nightly job).
- **Code / Tests:** file paths and test IDs, added during implementation.
- **Author:** the team member who implements (or designed, for *Designed only* rows) the requirement — Step 3 brief 3.4.2. Parts and owners: [`ARCHITECTURE.md`](./ARCHITECTURE.md) §7.
- **Status:** `Planned — Tier A/B` until the code is merged, then `Implemented`; `Designed only` = part of the complete design but not built for the Step 3 demo (brief 2.5). Tiers are defined in `ARCHITECTURE.md`.

| Req | Priority | Use case / feature | Design (control class / method) | Screen | Code | Tests | Author | Status |
|---|---|---|---|---|---|---|---|---|
| FR-1.1 | MVP | UC-01, F 5.1 | AuthController | IR-1.10 | `apps/api/src/control/auth_controller.rs`, `apps/api/src/boundary/http/auth.rs`, `apps/web/src/pages/LogIn.jsx` | `p4_auth.rs`: login_starts_a_session_and_me_returns_the_linked_worker; `LogIn.test.jsx` | Alpaslan Arslan | Implemented |
| FR-1.1.1 | MVP | UC-01, F 5.1 | AuthController | IR-1.10 | `apps/api/src/control/auth_controller.rs`, `apps/api/src/boundary/http/auth.rs`, `apps/web/src/pages/LogIn.jsx` | `p4_auth.rs`: login_starts_a_session_and_me_returns_the_linked_worker; `LogIn.test.jsx` | Alpaslan Arslan | Implemented |
| FR-1.1.2 | MVP | UC-01, F 5.1 | AuthController | IR-1.10 | `apps/api/src/control/auth_controller.rs`, `apps/api/src/boundary/http/auth.rs`, `apps/web/src/pages/LogIn.jsx` | `p4_auth.rs`: wrong_password_unknown_user_and_disabled_account_get_the_same_error; `LogIn.test.jsx` | Alpaslan Arslan | Implemented |
| FR-1.2 | MVP | UC-01, F 5.1 | AuthController | IR-1.10 | `apps/api/src/control/auth_controller.rs`, `apps/api/src/boundary/http/auth.rs` | `p4_auth.rs`: logout_ends_the_session | Alpaslan Arslan | Implemented |
| FR-1.3 | MVP | UC-01, F 5.2 | AuthController | — | `apps/api/src/entity/employee.rs`, `apps/api/src/control/auth_controller.rs` | `p4_auth.rs`: login_starts_a_session_and_me_returns_the_linked_worker; unit `employee::role_round_trips` | Alpaslan Arslan | Implemented |
| FR-1.4 | MVP | F 5.2 | AuthController (role check middleware) | — | `apps/api/src/boundary/http/extract.rs`, `apps/api/src/control/auth_controller.rs` | `p4_auth.rs`: a_wrong_role_gets_not_authorized; unit `auth_controller::require_allows_listed_roles_only` | Alpaslan Arslan | Implemented |
| FR-1.5 | MVP | UC-22, F 5.3 | AccountController | IR-1.9 | `apps/api/src/control/account_controller.rs`, `apps/api/src/boundary/http/accounts.rs`, `apps/web/src/pages/UserAdmin.jsx` | `p4_accounts.rs`: manager_creates_an_account_that_can_log_in, create_account_rejects_taken_username_bad_role_and_short_password; `UserAdmin.test.jsx` | Alpaslan Arslan | Implemented |
| FR-1.6 | MVP | UC-22, F 5.3 | AccountController | IR-1.9 | `apps/api/src/control/account_controller.rs`, `apps/api/src/boundary/http/accounts.rs`, `apps/web/src/pages/UserAdmin.jsx` | `p4_accounts.rs`: disabling_an_account_blocks_login_and_ends_its_sessions, manager_cannot_disable_their_own_account; `UserAdmin.test.jsx` | Alpaslan Arslan | Implemented |
| FR-1.7 | MVP | UC-22, F 5.3 | AccountController | IR-1.9 | `apps/api/src/control/account_controller.rs`, `apps/api/src/boundary/http/accounts.rs`, `apps/web/src/pages/UserAdmin.jsx` | `p4_accounts.rs`: link_is_one_to_one_and_null_unlinks; `UserAdmin.test.jsx` | Alpaslan Arslan | Implemented |
| FR-1.8 | v1 | UC-22, F 5.4 | AccountController | IR-1.9 |  |  | Alpaslan Arslan | Designed only (v1) |
| FR-1.9 | MVP | UC-22, F 5.3 | AccountController → Worker | IR-1.9 | `apps/api/src/control/account_controller.rs`, `apps/api/src/entity/worker.rs`, `apps/api/src/boundary/http/workers.rs`, `apps/web/src/pages/UserAdmin.jsx` | `p4_accounts.rs`: manager_adds_and_edits_worker_records, create_worker_validates_fields; `UserAdmin.test.jsx` | Alpaslan Arslan | Implemented |
| FR-1.9.1 | MVP | UC-22, F 5.3 | AccountController → Worker | IR-1.9 | `apps/api/src/control/account_controller.rs`, `apps/api/src/entity/worker.rs`, `apps/api/src/boundary/http/workers.rs`, `apps/web/src/pages/UserAdmin.jsx` | `p4_accounts.rs`: manager_adds_and_edits_worker_records; `UserAdmin.test.jsx` | Alpaslan Arslan | Implemented |
| FR-1.10 | MVP | UC-22, F 5.3 | AccountController → Worker.setActive() | IR-1.9 | `apps/api/src/control/account_controller.rs`, `apps/api/src/entity/worker.rs`, `apps/api/src/boundary/http/workers.rs`, `apps/web/src/pages/UserAdmin.jsx` | `p4_accounts.rs`: manager_adds_and_edits_worker_records; `UserAdmin.test.jsx` | Alpaslan Arslan | Implemented |
| FR-1.11 | v1 | UC-01, F 5.8 | AuthController | — |  |  | Alpaslan Arslan | Designed only (v1) |
| FR-1.12 | MVP | UC-01, F 2.9 | AuthController | IR-1.13 | `apps/api/src/boundary/http/extract.rs`, `apps/api/src/control/auth_controller.rs` | `p4_auth.rs`: unlinked_account_has_null_worker | Yaseen (screen), Alpaslan Arslan (API) | Implemented (API); screen Planned — Tier A |
| FR-2.1 | MVP | UC-02, F 1.1 | ClockController.handleBadgeTap() | IR-1.1 |  |  | Daniel Skliarov | Planned — Tier A |
| FR-2.1.1 | MVP | UC-04, F 1.1 | ClockController.handleBadgeTap() → Worker.findActiveByBadge() | IR-1.1 |  |  | Daniel Skliarov | Planned — Tier A |
| FR-2.1.2 | MVP | UC-02, UC-03, F 1.1, F 1.2, F 1.3 | ClockController.handleBadgeTap() → Shift.findOpenShift() | IR-1.1 |  |  | Daniel Skliarov | Planned — Tier A |
| FR-2.1.3 | MVP | UC-02, F 1.1 | ClockController.clockIn() → new Shift(...) | IR-1.1 |  |  | Daniel Skliarov | Planned — Tier A |
| FR-2.1.4 | MVP | UC-02, F 1.5 | ClockController.clockIn() → ScheduledShift.findMatching() | IR-1.1 |  |  | Daniel Skliarov | Planned — Tier A |
| FR-2.1.5 | MVP | UC-05, F 1.5 | ClockController.clockIn() | IR-1.1 |  |  | Daniel Skliarov | Planned — Tier A |
| FR-2.1.6 | MVP | UC-02, F 1.5 | ClockController.computeMinutesLate(), ClockKioskUI.showWelcome() | IR-1.1 |  |  | Daniel Skliarov | Planned — Tier A |
| FR-2.1.7 | MVP | UC-02, UC-03, F 1.12 | ClockKioskUI.isRepeatTap(), showLastMessage() | IR-1.1 |  |  | Daniel Skliarov | Planned — Tier A |
| FR-2.1.8 | MVP | UC-02, UC-03, F 1.12 | ClockKioskUI.tapBadge() | IR-1.1 |  |  | Daniel Skliarov | Planned — Tier A |
| FR-2.2 | MVP | UC-03, F 1.2 | ClockController.handleBadgeTap() | IR-1.1 |  |  | Daniel Skliarov | Planned — Tier A |
| FR-2.2.1 | MVP | UC-03, F 1.2 | ClockController.clockOut() → Shift.close() | IR-1.1 |  |  | Daniel Skliarov | Planned — Tier A |
| FR-2.2.2 | MVP | UC-03, F 1.2 | ClockKioskUI.showClockOut() | IR-1.1 |  |  | Daniel Skliarov | Planned — Tier A |
| FR-2.2.3 | — | — | *Removed (covered by FR-2.1.2)* | — | — | — | — | — |
| FR-2.3 | MVP | UC-15, F 1.4 | ClockController | IR-1.7 |  |  | Daniel Skliarov | Planned — Tier A |
| FR-2.4 | MVP | UC-02, UC-03, F 1.5 | Shift.addFlag(), ScheduledShift.getTimes() | — |  |  | Daniel Skliarov | Planned — Tier A |
| FR-2.4.1 | MVP | UC-14, F 1.5 | ScheduledShift.markMissed() | IR-1.7 |  |  | Daniel Skliarov | Planned — Tier B (count shown in Tier A) |
| FR-2.5 | MVP | UC-02, F 1.6 | ClockController.autoClose() | — |  |  | Daniel Skliarov | Planned — Tier A on tap, Tier B nightly job |
| FR-2.6 | v1 | F 1.7 | ClockController | IR-1.7 |  |  | Daniel Skliarov | Designed only (v1) |
| FR-2.7 | v1 | F 1.8 | ClockController | — |  |  | Daniel Skliarov | Designed only (v1) |
| FR-3.1 | MVP | UC-06, F 2.1 | ShiftClaimController | IR-1.2 |  |  | Yaseen | Planned — Tier A |
| FR-3.2 | MVP | UC-07, F 2.2 | ShiftClaimController | IR-1.3 |  |  | Yaseen | Planned — Tier A |
| FR-3.3 | MVP | UC-07, F 2.2 | ShiftClaimController | IR-1.3 |  |  | Yaseen | Planned — Tier A |
| FR-3.3.1 | MVP | UC-07, F 2.2 | ShiftClaimController | IR-1.3 |  |  | Yaseen | Planned — Tier A |
| FR-3.3.2 | MVP | UC-07, F 3.2 | ShiftClaimController | IR-1.3 |  |  | Yaseen | Planned — Tier A |
| FR-3.4 | MVP | UC-11, F 2.5 | TimeOffController | IR-1.12 | `apps/api/src/control/time_off_controller.rs`, `apps/api/src/boundary/http/time_off.rs`, `apps/web/src/pages/TimeOff.jsx` | `p4_time_off.rs`: worker_submits_and_sees_own_requests_supervisor_sees_the_queue; `TimeOff.test.jsx` | Alpaslan Arslan | Implemented |
| FR-3.4.1 | MVP | UC-11, F 2.5 | TimeOffController | IR-1.12 | `apps/api/src/control/time_off_controller.rs`, `apps/api/src/boundary/http/time_off.rs`, `apps/web/src/pages/TimeOff.jsx` | `p4_time_off.rs`: end_before_start_is_rejected; `TimeOff.test.jsx` | Alpaslan Arslan | Implemented |
| FR-3.5 | MVP | UC-12, F 2.5 | TimeOffController | IR-1.5 | `apps/api/src/control/time_off_controller.rs`, `apps/api/src/boundary/http/time_off.rs`, `apps/api/src/boundary/email_notifier.rs`, `apps/web/src/components/TimeOffApprovalPanel.jsx` | `p4_time_off.rs`: deny_leaves_the_schedule_and_emails_the_worker, only_a_supervisor_decides_and_unknown_actions_are_rejected; `TimeOffApprovalPanel.test.jsx` | Alpaslan Arslan | Implemented |
| FR-3.5.1 | MVP | UC-12, F 2.5 | TimeOffController → ScheduledShift.unassign() | IR-1.5 | `apps/api/src/control/time_off_controller.rs` | `p4_time_off.rs`: approve_reopens_only_future_published_shifts_inside_the_range; `TimeOffApprovalPanel.test.jsx` | Alpaslan Arslan | Implemented |
| FR-3.6 | MVP | UC-13, F 2.6, F 3.2 | AvailabilityController | IR-1.11 |  |  | Yaseen | Planned — Tier B |
| FR-3.6.1 | MVP | UC-13, F 2.6 | AvailabilityController | IR-1.11 |  |  | Yaseen | Planned — Tier B |
| FR-3.7 | v1 | UC-06, F 2.7 | ShiftClaimController | IR-1.2 |  |  | Yaseen | Designed only (v1) |
| FR-3.8 | MVP | UC-11, F 2.5 | TimeOffController | IR-1.12 | `apps/api/src/control/time_off_controller.rs`, `apps/api/src/boundary/http/time_off.rs`, `apps/web/src/pages/TimeOff.jsx` | `p4_time_off.rs`: worker_cancels_only_their_own_pending_request; `TimeOff.test.jsx` | Alpaslan Arslan | Implemented |
| FR-4.1 | MVP | UC-08, F 2.3 | SwapController | IR-1.2, IR-1.4 |  |  | Yaseen | Planned — Tier A |
| FR-4.1.1 | MVP | UC-08, F 2.3 | SwapController | IR-1.2, IR-1.4 |  |  | Yaseen | Planned — Tier A |
| FR-4.1.2 | MVP | UC-08, F 2.3 | SwapController | IR-1.2, IR-1.4 |  |  | Yaseen | Planned — Tier A |
| FR-4.1.3 | MVP | UC-08, F 2.3 | SwapController | IR-1.2, IR-1.4 |  |  | Yaseen | Planned — Tier A |
| FR-4.2 | MVP | UC-09, F 2.3 | SwapController | IR-1.4 |  |  | Yaseen | Planned — Tier A |
| FR-4.2.1 | MVP | UC-09, F 2.3 | SwapController | IR-1.4 |  |  | Yaseen | Planned — Tier B |
| FR-4.2.2 | MVP | UC-09, F 2.3 | SwapController | IR-1.4 |  |  | Yaseen | Planned — Tier A |
| FR-4.3 | MVP | UC-10, F 2.3 | SwapController | IR-1.5 |  |  | Yaseen | Planned — Tier A |
| FR-4.3.1 | MVP | UC-10, F 3.2 | SwapController | IR-1.5 |  |  | Yaseen | Planned — Tier A |
| FR-4.3.2 | MVP | UC-10, F 2.3 | SwapController | IR-1.5 |  |  | Yaseen | Planned — Tier A |
| FR-4.3.3 | MVP | UC-10, F 2.3 | SwapController | IR-1.5 |  |  | Yaseen | Planned — Tier B |
| FR-4.4 | MVP | UC-08, F 2.3 | SwapController | IR-1.4 |  |  | Yaseen | Planned — Tier B |
| FR-4.5 | MVP | UC-08, F 2.3 | SwapController | IR-1.4 |  |  | Yaseen | Planned — Tier B |
| FR-5.1 | MVP | UC-16, F 3.1 | ScheduleController | IR-1.6 |  |  | Jimmie Turner | Planned — Tier B (seed template in Tier A) |
| FR-5.1.1 | MVP | UC-16, F 3.1 | ScheduleController | IR-1.6 |  |  | Jimmie Turner | Planned — Tier B (seed template in Tier A) |
| FR-5.1.2 | MVP | UC-16, F 3.1 | ScheduleController | IR-1.6 |  |  | Jimmie Turner | Planned — Tier B (seed template in Tier A) |
| FR-5.2 | MVP | UC-23, F 3.2 | AccountController | IR-1.9 | `apps/api/src/control/account_controller.rs`, `apps/api/src/entity/worker.rs`, `apps/api/src/boundary/http/workers.rs`, `apps/web/src/pages/UserAdmin.jsx` | `p4_accounts.rs`: hour_cap_must_be_between_1_and_80; `UserAdmin.test.jsx` | Alpaslan Arslan | Implemented |
| FR-5.3 | MVP | UC-17, F 3.3 | ScheduleController | IR-1.6 |  |  | Jimmie Turner | Planned — Tier A |
| FR-5.3.1 | MVP | UC-17, F 3.3 | ScheduleController | IR-1.6 |  |  | Jimmie Turner | Planned — Tier A |
| FR-5.3.2 | MVP | UC-17, F 3.3 | ScheduleController | IR-1.6 |  |  | Jimmie Turner | Planned — Tier A |
| FR-5.3.3 | MVP | UC-17, F 3.3 | ScheduleController → ScheduleRun.computeCoverage() | IR-1.6 |  |  | Jimmie Turner | Planned — Tier A |
| FR-5.3.4 | MVP | UC-17, F 3.3 | ScheduleController → DemandTemplate.covers() | IR-1.6 |  |  | Jimmie Turner | Planned — Tier A |
| FR-5.3.5 | MVP | UC-17, F 3.3 | ScheduleController | IR-1.6 |  |  | Jimmie Turner | Planned — Tier A |
| FR-5.4 | MVP | UC-18, F 3.5 | ScheduleController | IR-1.6 |  |  | Jimmie Turner | Planned — Tier A |
| FR-5.5 | MVP | UC-19, F 3.4 | ScheduleController → ScheduleRun.publish() | IR-1.6 |  |  | Jimmie Turner | Planned — Tier A |
| FR-5.5.1 | MVP | UC-19, F 3.4 | ScheduleController | IR-1.6 |  |  | Jimmie Turner | Planned — Tier A |
| FR-5.6 | v1 | UC-17, F 3.10 | ScheduleController | IR-1.6 |  |  | Jimmie Turner | Designed only (v1) |
| FR-5.7 | v1 | UC-17, F 3.8 | ScheduleController | IR-1.6 |  |  | Jimmie Turner | Designed only (v1) |
| FR-6.1 | MVP | UC-14, F 4.1 | RosterController | IR-1.7 |  |  | Daniel Skliarov | Planned — Tier A |
| FR-6.2 | MVP | UC-14, F 4.2 | RosterController | IR-1.7 |  |  | Daniel Skliarov | Planned — Tier A |
| FR-6.3 | MVP | UC-21, F 4.3 | TimesheetController | IR-1.8 |  |  | Daniel Skliarov | Planned — Tier B |
| FR-6.4 | MVP | UC-20, F 4.4 | TimesheetController | IR-1.8 |  |  | Daniel Skliarov | Planned — Tier B |
| FR-6.5 | v1 | F 4.5 | TimesheetController | IR-1.8 |  |  | Daniel Skliarov | Designed only (v1) |

Non-functional requirements are traced in the test plan once it exists (performance and security checks rather than single classes).
