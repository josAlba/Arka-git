#!/usr/bin/env bash
# Espera a que los workflows indicados terminen en verde para un commit. Falla en cuanto uno acaba
# mal, o si se agotan los intentos sin que termine (o sin que se haya lanzado).
#
#   require-ci.sh <owner/repo> <sha> <workflow.yml>...
#
# Necesita GH_TOKEN con `actions: read`. CI_POLL_SECONDS (60) y CI_ATTEMPTS (100) ajustan la espera.
set -euo pipefail

repo="${1:?owner/repo}"
sha="${2:?sha del commit}"
shift 2
[[ $# -gt 0 ]] || { echo "Indica al menos un workflow" >&2; exit 1; }

poll="${CI_POLL_SECONDS:-60}"
attempts="${CI_ATTEMPTS:-100}"

for ((attempt = 1; attempt <= attempts; attempt++)); do
  pending=()
  # Un fallo puntual de la API se trata como «aún no se sabe» y se vuelve a preguntar.
  runs="$(gh api "repos/$repo/actions/runs?head_sha=$sha&per_page=100")" || runs='{"workflow_runs":[]}'
  for workflow in "$@"; do
    # La ejecución más reciente de ese workflow: «estado conclusión url».
    read -r status conclusion url < <(jq -r --arg path ".github/workflows/$workflow" '
      [.workflow_runs[] | select(.path == $path)] | max_by(.run_number)
      | if . == null then "none none -" else "\(.status) \(.conclusion) \(.html_url)" end' <<<"$runs")
    if [[ "$status" != completed ]]; then
      pending+=("$workflow")
    elif [[ "$conclusion" != success ]]; then
      echo "::error title=CI::$workflow terminó en «$conclusion» para $sha: $url" >&2
      exit 1
    fi
  done
  if [[ ${#pending[@]} -eq 0 ]]; then
    echo "CI en verde para $sha: $*"
    exit 0
  fi
  echo "Esperando a ${pending[*]} (intento $attempt de $attempts)…"
  if [[ $attempt -lt $attempts ]]; then sleep "$poll"; fi
done

echo "::error title=CI::Sin resultado de ${pending[*]} para $sha. El commit necesita un push a main o develop, o una PR abierta." >&2
exit 1
