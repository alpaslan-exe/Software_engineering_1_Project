/** @author Yaseen (P3)
 * Simple table. columns: [{ key, header, render?(row) }]. Scrolls sideways inside its box on a
 * 360 px screen so the page itself never scrolls horizontally (NFR-1.1).
 */
export default function DataTable({ columns, rows, rowKey = 'id', empty = 'Nothing to show.' }) {
  if (!rows || rows.length === 0) return <p className="empty">{empty}</p>;
  return (
    <div className="table-wrap">
      <table>
        <thead>
          <tr>{columns.map((c) => <th key={c.key} scope="col">{c.header}</th>)}</tr>
        </thead>
        <tbody>
          {rows.map((row) => (
            <tr key={row[rowKey]}>
              {columns.map((c) => <td key={c.key}>{c.render ? c.render(row) : row[c.key]}</td>)}
            </tr>
          ))}
        </tbody>
      </table>
    </div>
  );
}
