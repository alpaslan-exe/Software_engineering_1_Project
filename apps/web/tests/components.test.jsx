/** @author Yaseen (P3) */
import { describe, expect, it, vi } from 'vitest';
import { render, screen } from '@testing-library/react';
import userEvent from '@testing-library/user-event';
import Confirm from '../src/components/Confirm.jsx';
import DataTable from '../src/components/DataTable.jsx';

describe('Confirm', () => {
  it('renders nothing while closed', () => {
    const { container } = render(<Confirm open={false} title="Cancel swap?" onConfirm={() => {}} onCancel={() => {}} />);
    expect(container).toBeEmptyDOMElement();
  });
  it('calls onConfirm and onCancel from its two buttons', async () => {
    const onConfirm = vi.fn();
    const onCancel = vi.fn();
    render(<Confirm open title="Cancel swap?" confirmLabel="Yes, cancel" onConfirm={onConfirm} onCancel={onCancel}>Are you sure?</Confirm>);
    await userEvent.click(screen.getByRole('button', { name: 'Yes, cancel' }));
    await userEvent.click(screen.getByRole('button', { name: 'Cancel' }));
    expect([onConfirm.mock.calls.length, onCancel.mock.calls.length]).toEqual([1, 1]);
  });
});

describe('DataTable', () => {
  const columns = [{ key: 'name', header: 'Name' }, { key: 'hours', header: 'Hours', render: (r) => `${r.hours} h` }];
  it('shows the empty text when there are no rows', () => {
    render(<DataTable columns={columns} rows={[]} empty="No shifts." />);
    expect(screen.getByText('No shifts.')).toBeInTheDocument();
  });
  it('renders headers and rows with custom cell rendering', () => {
    render(<DataTable columns={columns} rows={[{ id: 1, name: 'Maya', hours: 8 }]} />);
    expect(screen.getByRole('columnheader', { name: 'Hours' })).toBeInTheDocument();
    expect(screen.getByText('8 h')).toBeInTheDocument();
  });
});
