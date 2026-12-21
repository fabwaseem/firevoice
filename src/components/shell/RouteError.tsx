import { isRouteErrorResponse, useNavigate, useRouteError } from "react-router";
import { Home, RotateCcw, TriangleAlert } from "@/components/icons";
import { Button } from "@/components/ui";
import { TitleBar } from "./TitleBar";

/** Friendly fallback for any error thrown while rendering a view. `inPage`: inside the shell, in place of the page
 * that failed (the sidebar stays, so the person can go elsewhere); otherwise the whole window. */
export function RouteError({ inPage }: { inPage?: boolean } = {}) {
  const error = useRouteError();
  const navigate = useNavigate();
  const message = isRouteErrorResponse(error) ? `${error.status} ${error.statusText}` : error instanceof Error ? error.message : String(error);

  const card = (
    <div role="alert" className="surface-raised w-full max-w-md rounded-2xl p-6 text-center">
      <div className="mx-auto mb-4 flex size-12 items-center justify-center rounded-2xl bg-bad-soft text-bad">
        <TriangleAlert className="size-6" />
      </div>
      <h1 className="text-[17px] font-semibold text-ink">This page ran into a problem</h1>
      <p className="mt-1 text-[13px] text-muted">Nothing you made is lost. Try the page again, or go to another one.</p>
      <details className="mt-3 text-left text-[12px] text-faint">
        <summary className="cursor-pointer text-center select-none">Technical details</summary>
        <p className="mt-1.5 break-words font-mono text-[11.5px]">{message}</p>
      </details>
      <div className="mt-5 flex justify-center gap-2">
        <Button variant="ghost" onClick={() => navigate("/")} leading={<Home className="size-4" />}>Go home</Button>
        <Button variant="primary" leading={<RotateCcw className="size-4" />} onClick={() => window.location.reload()}>
          Reload
        </Button>
      </div>
    </div>
  );
  if (inPage) return <div className="flex min-h-[60vh] items-center justify-center">{card}</div>;
  return (
    <div className="ambient flex h-full flex-col">
      <TitleBar />
      <div data-tauri-drag-region className="flex flex-1 items-center justify-center p-6">
        {card}
      </div>
    </div>
  );
}
