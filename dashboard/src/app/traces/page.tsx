"use client";

import Link from "next/link";
import { useQuery } from "@tanstack/react-query";
import { api, withProject } from "@/lib/api";
import { EmptyState, ErrorState, LoadingState } from "@/components/states";

type Trace = { id: string; name: string; status: string; duration_ms?: number; started_at: string };

export default function TracesPage() {
  const query = useQuery({
    queryKey: ["traces"],
    queryFn: () => api<{ items: Trace[] }>(withProject("/api/v1/traces")),
  });
  if (query.isLoading) return <LoadingState />;
  if (query.error) return <ErrorState error={query.error} />;
  const items = query.data?.items ?? [];
  return (
    <div className="space-y-4">
      <h1 className="text-2xl font-semibold">Trace explorer</h1>
      {items.length === 0 ? (
        <EmptyState label="No traces ingested yet." />
      ) : (
        <div className="card overflow-x-auto">
          <table className="w-full text-left text-sm">
            <thead className="text-slate-400">
              <tr>
                <th className="py-2">Name</th>
                <th>Status</th>
                <th>Duration</th>
                <th>Started</th>
              </tr>
            </thead>
            <tbody>
              {items.map((trace) => (
                <tr key={trace.id} className="border-t border-slate-800">
                  <td className="py-2">
                    <Link className="text-sky-300" href={`/traces/${trace.id}`}>{trace.name}</Link>
                  </td>
                  <td>{trace.status}</td>
                  <td>{trace.duration_ms ?? "-"} ms</td>
                  <td>{new Date(trace.started_at).toLocaleString()}</td>
                </tr>
              ))}
            </tbody>
          </table>
        </div>
      )}
    </div>
  );
}
