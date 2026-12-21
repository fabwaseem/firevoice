import type { UseQueryResult } from "@tanstack/react-query";
import type { Voice } from "@/lib/api/types";

/** The voices as <option>s for a plain voice list. While they load, or when they could not be loaded, the list says
 * so instead of looking empty (which read as "you have no voices"). */
export function VoiceOptions({ voices, tagline = false }: { voices: UseQueryResult<Voice[]>; tagline?: boolean }) {
  if (voices.isLoading) return <option disabled value="__loading">Loading voices…</option>;
  if (voices.isError && !voices.data) return <option disabled value="__error">Could not load voices. Open Voices to try again.</option>;
  return (
    <>
      {(voices.data ?? []).map((v) => (
        <option key={v.voice_id} value={v.voice_id}>
          {v.name || v.voice_id}
          {tagline && v.tagline ? `, ${v.tagline}` : ""}
        </option>
      ))}
    </>
  );
}
