import { ChevronDown } from 'lucide-react';
import type { ComponentPropsWithoutRef } from 'react';
import './select.css';

type SelectProps = ComponentPropsWithoutRef<'select'> & { status?: boolean };

export function Select({ status, ...props }: SelectProps) {
  return <span className="select-field">
    <select {...props} data-status={status ? props.value : undefined} />
    <ChevronDown aria-hidden="true" />
  </span>;
}
