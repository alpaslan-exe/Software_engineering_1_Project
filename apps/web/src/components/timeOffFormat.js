/** @author Alpaslan Arslan (P4) */
/**
 * Formats a YYYY-MM-DD range for display, e.g. "Thu Dec 10 to Sat Dec 12".
 * Dates are calendar dates, so they are parsed without a time zone shift.
 */
function parse(date) {
  const [y, m, d] = date.split('-').map(Number);
  return new Date(Date.UTC(y, m - 1, d));
}

const FMT = new Intl.DateTimeFormat('en-US', {
  weekday: 'short',
  month: 'short',
  day: 'numeric',
  timeZone: 'UTC',
});

export function formatDate(date) {
  return FMT.format(parse(date)).replace(',', '');
}

export function formatDateRange(start, end) {
  return start === end ? formatDate(start) : `${formatDate(start)} to ${formatDate(end)}`;
}
