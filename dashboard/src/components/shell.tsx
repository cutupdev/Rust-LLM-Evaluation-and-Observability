"use client";

import Link from "next/link";
import { usePathname } from "next/navigation";

const links = [
  ["/", "Overview"],
  ["/traces", "Traces"],
  ["/evaluations", "Evaluations"],
  ["/datasets", "Datasets"],
  ["/experiments", "Experiments"],
  ["/settings", "Settings"],
];

export function Shell({ children }: { children: React.ReactNode }) {
  const pathname = usePathname();
  if (pathname === "/login") return <>{children}</>;
  return (
    <div className="min-h-screen md:grid md:grid-cols-[220px_1fr]">
      <aside className="border-b border-slate-800 p-4 md:border-b-0 md:border-r">
        <div className="mb-6 text-lg font-semibold">LLM Eval</div>
        <nav className="flex flex-wrap gap-2 md:flex-col">
          {links.map(([href, label]) => (
            <Link
              key={href}
              href={href}
              className={`rounded-lg px-3 py-2 text-sm ${pathname === href ? "bg-slate-800 text-sky-300" : "text-slate-300 hover:bg-slate-900"}`}
            >
              {label}
            </Link>
          ))}
        </nav>
      </aside>
      <main className="p-4 md:p-8">{children}</main>
    </div>
  );
}
