export function StudioProgressBar({
  label,
  value,
  max = 100,
  className = 'h-1.5 w-full'
}: {
  label: string;
  value?: number | null;
  max?: number;
  className?: string;
}) {
  const normalized = typeof value === 'number' && Number.isFinite(value)
    ? Math.max(0, Math.min(max, value))
    : undefined;

  return (
    <progress
      aria-label={label}
      max={max}
      value={normalized}
      className={`block overflow-hidden rounded-full [&::-webkit-progress-bar]:bg-fusion-raised [&::-webkit-progress-value]:bg-fusion-accent ${className}`}
    />
  );
}
