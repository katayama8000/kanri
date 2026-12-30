#!/usr/bin/env bash
set -euo pipefail

cd "$(dirname "$0")/.."
# Never use a developer's regular Compose project or volume.
export COMPOSE_PROJECT_NAME="kanri-smoke-$(date +%s)-$$"
export KANRI_PORT=0
export COMPOSE_FILE=compose.yaml

cleanup() {
    if [[ $? != 0 ]]; then docker compose logs kanri; fi
    docker compose down --volumes --rmi local
}
trap cleanup EXIT

wait_for_server() {
    local address
    address=$(docker compose port kanri 8080)
    [[ "$address" == 127.0.0.1:* ]]
    url="http://$address"
    curl --retry 20 --retry-delay 1 --retry-connrefused --retry-all-errors \
        -fsS "$url/health"
}

check_issue() {
    curl --retry 10 --retry-delay 1 --retry-all-errors -fsS "$url/issues/$id" |
        jq -e --arg id "$id" '.id == $id and .title == "Keep me" and .version == 1'
}

docker compose up --build -d
wait_for_server
docker cp "$(docker compose ps -q kanri)":/LICENSE - | tar -xOf - | cmp LICENSE -
curl -fsS "$url/issues" | jq -e '. == []'
id=$(curl -fsS -H 'Content-Type: application/json' -d '{"title":"Keep me"}' "$url/issues" | jq -er '.id')
check_issue

docker compose restart kanri
wait_for_server
check_issue

# Replace the container while retaining the named volume, as during an upgrade.
before=$(docker compose ps -q kanri)
docker compose up --build --force-recreate -d
wait_for_server
[[ "$(docker compose ps -q kanri)" != "$before" ]]
check_issue
