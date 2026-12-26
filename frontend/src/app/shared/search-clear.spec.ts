import { TestBed } from '@angular/core/testing';
import { SearchClear } from './search-clear';

describe('SearchClear', () => {
  it('shows with something typed, and empties the field as if by hand', () => {
    const field = document.createElement('input');
    field.value = 'house';
    const typed = vi.fn();
    field.addEventListener('input', () => typed(field.value));
    const fixture = TestBed.createComponent(SearchClear);
    fixture.componentRef.setInput('field', field);
    fixture.componentRef.setInput('typed', '');
    fixture.detectChanges();
    const key = () => (fixture.nativeElement as HTMLElement).querySelector('button');
    expect(key()).toBeNull();
    fixture.componentRef.setInput('typed', 'house');
    fixture.detectChanges();
    key()!.click();
    expect(typed).toHaveBeenCalledExactlyOnceWith('');
  });
});
