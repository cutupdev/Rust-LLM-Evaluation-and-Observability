export function LoadingState({ label = "Loading" }: { label?: string }) {
  return <div className="card text-slate-400">{label}…</div>;
}

export function EmptyState({ label }: { label: string }) {
  return <div className="card text-slate-400">{label}</div>;
}

export function ErrorState({ error }: { error: unknown }) {
  return <div className="card text-rose-300">{error instanceof Error ? error.message : "Request failed"}</div>;
}
