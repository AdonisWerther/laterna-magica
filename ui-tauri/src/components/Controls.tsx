import { useState, type ReactNode } from "react";
import { ChevronDown, ChevronRight, ChevronUp, Eye, EyeOff, RotateCcw } from "lucide-react";

export interface ModuleAccordionProps {
  rgb: string;
  icon: ReactNode;
  label: string;
  expanded: boolean;
  onToggleExpand: () => void;
  active?: boolean;
  onToggleActive?: () => void;
  onReset?: () => void;
  collapsedRight?: ReactNode;
  collapsedSub?: string;
  headerExtra?: ReactNode;
  children: ReactNode;
}

export function ModuleAccordion({
  rgb,
  icon,
  label,
  expanded,
  onToggleExpand,
  active = true,
  onToggleActive,
  onReset,
  collapsedRight,
  collapsedSub,
  headerExtra,
  children,
}: ModuleAccordionProps) {
  const style = { "--m-rgb": rgb } as React.CSSProperties;

  if (!expanded) {
    return (
      <button type="button" className="module-collapsed" style={style} onClick={onToggleExpand}>
        <div className="module-title-group">
          <span className="module-icon">{icon}</span>
          <div style={{ display: "flex", flexDirection: "column", minWidth: 0 }}>
            <span className="module-label">{label}</span>
            {collapsedSub && <span className="module-sublabel">{collapsedSub}</span>}
          </div>
        </div>
        <div style={{ display: "flex", alignItems: "center", gap: 6, flexShrink: 0 }}>
          {collapsedRight}
          <ChevronDown size={14} strokeWidth={1.9} style={{ color: "rgba(236,239,244,0.58)" }} />
        </div>
      </button>
    );
  }

  return (
    <div className="module-expanded" style={style}>
      <div className="module-expanded-header" onClick={onToggleExpand}>
        <div className="module-title-group">
          <span className="module-icon">{icon}</span>
          <span className="module-label">{label}</span>
        </div>
        <div className="module-actions" onClick={(e) => e.stopPropagation()}>
          {headerExtra}
          {onToggleActive && (
            <button
              type="button"
              className={`mod-icon-btn ${active ? "" : "is-off"}`}
              onClick={onToggleActive}
              title={active ? "Deaktivieren" : "Aktivieren"}
            >
              {active ? <Eye size={13.5} strokeWidth={1.9} /> : <EyeOff size={13.5} strokeWidth={1.9} />}
            </button>
          )}
          {onReset && (
            <button type="button" className="mod-icon-btn" onClick={onReset} title="Zurücksetzen">
              <RotateCcw size={12.5} strokeWidth={1.9} />
            </button>
          )}
          <button type="button" className="mod-icon-btn" onClick={onToggleExpand} title="Einklappen">
            <ChevronUp size={14} strokeWidth={1.9} />
          </button>
        </div>
      </div>
      <div className="module-expanded-body">{children}</div>
    </div>
  );
}

export interface SliderRowProps {
  label: string;
  value: number;
  min: number;
  max: number;
  step?: number;
  defaultValue?: number;
  format?: (v: number) => string;
  onChange: (v: number) => void;
  onCommit?: (v: number) => void;
  rgb?: string;
}

export function SliderRow({
  label,
  value,
  min,
  max,
  step = 0.01,
  defaultValue,
  format,
  onChange,
  onCommit,
  rgb,
}: SliderRowProps) {
  const safeVal = Number.isFinite(value) ? Math.min(max, Math.max(min, value)) : min;
  const pct = max > min ? ((safeVal - min) / (max - min)) * 100 : 0;
  const display = format ? format(safeVal) : safeVal.toFixed(2);
  const style: React.CSSProperties = {
    "--pct": `${pct.toFixed(2)}%`,
    ...(rgb ? { "--m-rgb": rgb } : {}),
  } as React.CSSProperties;

  return (
    <div
      className="sl-row"
      onDoubleClick={() => {
        if (defaultValue !== undefined) {
          onChange(defaultValue);
          onCommit?.(defaultValue);
        }
      }}
    >
      <span className="sl-label" title={label}>
        {label}
      </span>
      <div className="sl-track-wrap">
        <input
          type="range"
          className="sl-input"
          style={style}
          min={min}
          max={max}
          step={step}
          value={safeVal}
          onChange={(e) => onChange(parseFloat(e.target.value))}
          onMouseUp={(e) => onCommit?.(parseFloat((e.target as HTMLInputElement).value))}
          onTouchEnd={(e) => onCommit?.(parseFloat((e.target as HTMLInputElement).value))}
          onKeyUp={(e) => onCommit?.(parseFloat((e.target as HTMLInputElement).value))}
        />
      </div>
      <span className="sl-val tabular">{display}</span>
    </div>
  );
}

export interface ToggleRowProps {
  label: string;
  checked: boolean;
  onChange: (v: boolean) => void;
  small?: boolean;
  rgb?: string;
}

export function ToggleRow({ label, checked, onChange, small, rgb }: ToggleRowProps) {
  const style = rgb ? ({ "--m-rgb": rgb } as React.CSSProperties) : undefined;
  return (
    <div className="toggle-row" style={style}>
      <span className="toggle-label">{label}</span>
      <button
        type="button"
        role="switch"
        aria-checked={checked}
        className={`pill-switch ${checked ? "is-on" : ""} ${small ? "sm" : ""}`}
        onClick={() => onChange(!checked)}
      >
        <span className="pill-switch-knob" />
      </button>
    </div>
  );
}

export interface SegOption<T extends string> {
  value: T;
  label: string;
}

export function SegmentedBar<T extends string>({
  options,
  value,
  onChange,
  rgb,
}: {
  options: SegOption<T>[];
  value: T;
  onChange: (v: T) => void;
  rgb?: string;
}) {
  const style = rgb ? ({ "--m-rgb": rgb } as React.CSSProperties) : undefined;
  return (
    <div className="seg-bar" style={style}>
      {options.map((opt) => (
        <button
          key={opt.value}
          type="button"
          className={`seg-btn ${opt.value === value ? "is-active" : ""}`}
          onClick={() => onChange(opt.value)}
        >
          {opt.label}
        </button>
      ))}
    </div>
  );
}

export function SubSection({
  title,
  defaultOpen = false,
  onOpenChange,
  children,
}: {
  title: string;
  defaultOpen?: boolean;
  onOpenChange?: (open: boolean) => void;
  children: ReactNode;
}) {
  const [open, setOpen] = useState(defaultOpen);
  return (
    <div className="sub-details">
      <button
        type="button"
        className="sub-details-trigger"
        onClick={() => {
          const next = !open;
          setOpen(next);
          onOpenChange?.(next);
        }}
      >
        <span>{title}</span>
        {open ? <ChevronDown size={12.5} /> : <ChevronRight size={12.5} />}
      </button>
      {open && <div className="sub-details-body">{children}</div>}
    </div>
  );
}
