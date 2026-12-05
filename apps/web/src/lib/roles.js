/** @author Yaseen (P3)
 * Role -> landing page and sidebar menu (architecture doc §7, P3 foundation).
 */
export const HOME = { worker: '/home', supervisor: '/queue', manager: '/builder' };

export const MENU = {
  worker: [
    { to: '/home', label: 'Home' },
    { to: '/schedule', label: 'My Schedule' },
    { to: '/open-shifts', label: 'Open Shifts' },
    { to: '/swaps', label: 'Swap Inbox' },
    { to: '/time-off', label: 'Time Off' },
    { to: '/availability', label: 'Availability' },
  ],
  supervisor: [
    { to: '/queue', label: 'Supervisor Queue' },
    { to: '/roster', label: 'Live Roster' },
    { to: '/timesheets', label: 'Timesheets' },
  ],
  manager: [
    { to: '/builder', label: 'Schedule Builder' },
    { to: '/roster', label: 'Live Roster' },
    { to: '/timesheets', label: 'Timesheets' },
    { to: '/admin', label: 'User Admin' },
  ],
};

export const homePathFor = (role) => HOME[role] || '/login';
