import { useMemo, useState } from 'react';
import { Badge, type BadgeTone } from './Badge';
import { Icon } from './Icon';
import { useI18n } from '../../lib/i18n';

export interface MultiSelectOption<T extends string | number = number> {
  value: T;
  label: string;
  subtitle?: string;
  group?: string;
  badge?: string;
  badgeTone?: BadgeTone;
  disabled?: boolean;
  locked?: boolean;
  lockedSelected?: boolean;
}

export interface MultiSelectProps<T extends string | number = number> {
  label?: string;
  hint?: string;
  placeholder?: string;
  searchPlaceholder?: string;
  emptyText?: string;
  options: MultiSelectOption<T>[];
  selected: T[];
  onChange: (next: T[]) => void;
  defaultOpen?: boolean;
  maxListHeight?: number;
  disabled?: boolean;
  showSelectAll?: boolean;
}

export function MultiSelect<T extends string | number = number>({
  label,
  hint,
  placeholder,
  searchPlaceholder,
  emptyText,
  options,
  selected,
  onChange,
  defaultOpen = false,
  maxListHeight = 240,
  disabled = false,
  showSelectAll = true,
}: MultiSelectProps<T>) {
  const { t } = useI18n();
  const [open, setOpen] = useState(defaultOpen);
  const [search, setSearch] = useState('');

  const selectedSet = useMemo(() => new Set<T>(selected), [selected]);

  const optionByValue = useMemo(() => {
    const map = new Map<T, MultiSelectOption<T>>();
    for (const opt of options) {
      map.set(opt.value, opt);
    }
    return map;
  }, [options]);

  const visibleChips = useMemo(() => {
    const chips: MultiSelectOption<T>[] = [];
    const seen = new Set<T>();
    for (const opt of options) {
      if (opt.lockedSelected && !seen.has(opt.value)) {
        seen.add(opt.value);
        chips.push(opt);
      }
    }
    for (const val of selected) {
      if (seen.has(val)) continue;
      const opt = optionByValue.get(val);
      if (opt) {
        seen.add(val);
        chips.push(opt);
      }
    }
    return chips;
  }, [options, selected, optionByValue]);

  const filteredOptions = useMemo(() => {
    const q = search.trim().toLowerCase();
    if (!q) return options;
    return options.filter(
      (opt) =>
        opt.label.toLowerCase().includes(q) ||
        (opt.subtitle ?? '').toLowerCase().includes(q) ||
        (opt.group ?? '').toLowerCase().includes(q) ||
        (opt.badge ?? '').toLowerCase().includes(q),
    );
  }, [options, search]);

  const groupedOptions = useMemo(() => {
    const hasGroups = filteredOptions.some((o) => Boolean(o.group && o.group.trim()));
    if (!hasGroups) {
      return [{ groupName: '', items: filteredOptions }];
    }
    const groups = new Map<string, MultiSelectOption<T>[]>();
    for (const opt of filteredOptions) {
      const key = opt.group?.trim() || t('أخرى', 'Other');
      const list = groups.get(key) ?? [];
      list.push(opt);
      groups.set(key, list);
    }
    return Array.from(groups.entries()).map(([groupName, items]) => ({ groupName, items }));
  }, [filteredOptions, t]);

  function toggleValue(opt: MultiSelectOption<T>) {
    if (disabled || opt.disabled || opt.locked) return;
    if (selectedSet.has(opt.value)) {
      onChange(selected.filter((v) => v !== opt.value));
    } else {
      onChange([...selected, opt.value]);
    }
  }

  function removeChip(opt: MultiSelectOption<T>) {
    if (disabled || opt.disabled || opt.locked || opt.lockedSelected) return;
    onChange(selected.filter((v) => v !== opt.value));
  }

  function selectFiltered() {
    if (disabled) return;
    const next = new Set<T>(selected);
    for (const opt of filteredOptions) {
      if (!opt.disabled && !opt.locked) {
        next.add(opt.value);
      }
    }
    onChange(Array.from(next));
  }

  function clearSelected() {
    if (disabled) return;
    const next = selected.filter((v) => {
      const opt = optionByValue.get(v);
      return opt?.locked || opt?.lockedSelected;
    });
    onChange(next);
  }

  function toggleGroup(items: MultiSelectOption<T>[]) {
    if (disabled) return;
    const selectable = items.filter((o) => !o.disabled && !o.locked);
    if (selectable.length === 0) return;
    const allSelected = selectable.every((o) => selectedSet.has(o.value));
    const next = new Set<T>(selected);
    if (allSelected) {
      for (const opt of selectable) next.delete(opt.value);
    } else {
      for (const opt of selectable) next.add(opt.value);
    }
    onChange(Array.from(next));
  }

  const selectableFilteredCount = filteredOptions.filter((o) => !o.disabled && !o.locked).length;
  const totalSelectedCount = visibleChips.length;

  return (
    <div className={`ids-ms${open ? ' is-open' : ''}${disabled ? ' is-disabled' : ''}`}>
      {label && (
        <div className="ids-label">
          <span>{label}</span>
          {totalSelectedCount > 0 && (
            <span className="ids-ms-count">
              {t(`محدد ${totalSelectedCount} من ${options.length}`, `${totalSelectedCount} / ${options.length} selected`)}
            </span>
          )}
        </div>
      )}

      <div
        role="button"
        tabIndex={disabled ? -1 : 0}
        aria-expanded={open}
        className="ids-ms-trigger"
        onClick={() => {
          if (!disabled) setOpen((prev) => !prev);
        }}
        onKeyDown={(e) => {
          if (disabled) return;
          if (e.key === 'Enter' || e.key === ' ') {
            e.preventDefault();
            setOpen((prev) => !prev);
          }
        }}
      >
        <div className="ids-ms-chips">
          {visibleChips.length === 0 ? (
            <span className="ids-ms-placeholder">
              {placeholder ?? t('اضغط للاختيار من القائمة...', 'Click to select items...')}
            </span>
          ) : (
            visibleChips.map((chip) => (
              <span
                key={String(chip.value)}
                className={`ids-ms-chip${chip.locked || chip.lockedSelected ? ' is-locked' : ''}`}
                onClick={(e) => e.stopPropagation()}
              >
                <span className="ids-ms-chip-label">{chip.label}</span>
                {chip.badge && (
                  <span className="ids-ms-chip-tag">{chip.badge}</span>
                )}
                {!(chip.locked || chip.lockedSelected) && !disabled && (
                  <button
                    type="button"
                    className="ids-ms-chip-x"
                    aria-label={t(`إزالة ${chip.label}`, `Remove ${chip.label}`)}
                    onClick={() => removeChip(chip)}
                  >
                    ✕
                  </button>
                )}
              </span>
            ))
          )}
        </div>
        <span className="ids-ms-caret" aria-hidden="true">
          {open ? '▲' : '▼'}
        </span>
      </div>

      {hint && <div className="ids-field-hint">{hint}</div>}

      {open && !disabled && (
        <div className="ids-ms-panel">
          <div className="ids-ms-toolbar">
            <div className="ids-ms-search-wrap">
              <span className="ids-input-icon">
                <Icon name="search" size={14} />
              </span>
              <input
                type="text"
                className="ids-ms-search"
                value={search}
                onChange={(e) => setSearch(e.target.value)}
                placeholder={searchPlaceholder ?? t('بحث سريع في الخيارات...', 'Search options...')}
                autoFocus
              />
              {search && (
                <button
                  type="button"
                  className="ids-input-action"
                  onClick={() => setSearch('')}
                  aria-label={t('مسح البحث', 'Clear search')}
                >
                  ✕
                </button>
              )}
            </div>
            <div className="ids-ms-actions">
              {showSelectAll && selectableFilteredCount > 0 && (
                <button
                  type="button"
                  className="ids-ms-action-btn"
                  onClick={selectFiltered}
                >
                  {search.trim()
                    ? t(`تحديد المطابق (${selectableFilteredCount})`, `Select matched (${selectableFilteredCount})`)
                    : t('تحديد الكل', 'Select All')}
                </button>
              )}
              {selected.length > 0 && (
                <button
                  type="button"
                  className="ids-ms-action-btn is-muted"
                  onClick={clearSelected}
                >
                  {t('مسح التحديد', 'Clear')}
                </button>
              )}
              <button
                type="button"
                className="ids-ms-action-btn is-done"
                onClick={() => setOpen(false)}
              >
                {t('تم', 'Done')}
              </button>
            </div>
          </div>

          <div className="ids-ms-list" style={{ maxHeight: maxListHeight }}>
            {filteredOptions.length === 0 ? (
              <div className="ids-ms-empty">
                {emptyText ?? t('لا توجد نتائج مطابقة للبحث', 'No matching options')}
              </div>
            ) : (
              groupedOptions.map((grp) => {
                const selectableInGroup = grp.items.filter((o) => !o.disabled && !o.locked);
                const allGroupSelected =
                  selectableInGroup.length > 0 &&
                  selectableInGroup.every((o) => selectedSet.has(o.value));
                return (
                  <div key={grp.groupName || '__flat__'} className="ids-ms-group">
                    {grp.groupName && (
                      <div className="ids-ms-group-head">
                        <span>{grp.groupName}</span>
                        {showSelectAll && selectableInGroup.length > 0 && (
                          <button
                            type="button"
                            className="ids-ms-group-toggle"
                            onClick={() => toggleGroup(grp.items)}
                          >
                            {allGroupSelected
                              ? t('إلغاء تحديد الفئة', 'Unselect group')
                              : t(`تحديد الكل (${selectableInGroup.length})`, `Select all (${selectableInGroup.length})`)}
                          </button>
                        )}
                      </div>
                    )}
                    {grp.items.map((opt) => {
                      const isChecked = Boolean(opt.lockedSelected) || selectedSet.has(opt.value);
                      const isLocked = Boolean(opt.locked || opt.lockedSelected);
                      return (
                        <button
                          key={String(opt.value)}
                          type="button"
                          disabled={opt.disabled}
                          className={`ids-ms-option${isChecked ? ' is-selected' : ''}${isLocked ? ' is-locked' : ''}`}
                          onClick={() => toggleValue(opt)}
                        >
                          <span className="ids-ms-check" aria-hidden="true">
                            {isChecked ? '✓' : ''}
                          </span>
                          <span className="ids-ms-opt-text">
                            <span className="ids-ms-opt-label">{opt.label}</span>
                            {opt.subtitle && (
                              <span className="ids-ms-opt-sub">{opt.subtitle}</span>
                            )}
                          </span>
                          {opt.badge && (
                            <Badge tone={opt.badgeTone ?? 'neutral'}>{opt.badge}</Badge>
                          )}
                        </button>
                      );
                    })}
                  </div>
                );
              })
            )}
          </div>
        </div>
      )}
    </div>
  );
}
