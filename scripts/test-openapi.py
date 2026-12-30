"""Exercise every documented operation against a disposable Kanri workspace."""

import json
import os
from http.cookiejar import CookieJar
from pathlib import Path
import subprocess
import tempfile
import time
from urllib.error import HTTPError
from urllib.request import HTTPCookieProcessor, Request, build_opener

import pexpect
import yaml
from jsonschema import Draft202012Validator, FormatChecker
from openapi_spec_validator import validate

spec = yaml.safe_load(Path("openapi.yaml").read_text())
validate(spec)
validator = Draft202012Validator(spec, format_checker=FormatChecker())
operations = {
    op["operationId"]: (method.upper(), path, op)
    for path, methods in spec["paths"].items()
    for method, op in methods.items()
    if method in {"get", "post", "put", "delete", "patch", "options", "head", "trace"}
}
covered = set()
client = build_opener(HTTPCookieProcessor(CookieJar()))


def call(name, body=None, expected=200, **params):
    method, path, operation = operations[name]
    request = Request(base + path.format(**params), method=method)
    if body is not None:
        schema = operation["requestBody"]["content"]["application/json"]["schema"]
        validator.evolve(schema=schema).validate(body)
        request.add_header("Content-Type", "application/json")
        request.data = json.dumps(body).encode()
    try:
        response = client.open(request, timeout=5)
    except HTTPError as error:
        response = error
    with response:
        data = response.read()
        assert response.status == expected, (name, response.status, data)
        definition = operation["responses"][str(expected)]
        if "$ref" in definition:
            definition = spec["components"]["responses"][definition["$ref"].split("/")[-1]]
        if expected < 300:
            covered.add(name)
        if "Set-Cookie" in definition.get("headers", {}):
            assert "kanri_session=" in response.headers["Set-Cookie"]
        if "content" not in definition:
            assert not data, name
            return
        mime = response.headers.get_content_type()
        schema = definition["content"][mime]["schema"]
        value = json.loads(data) if mime == "application/json" else data.decode()
        validator.evolve(schema=schema).validate(value)
        return value


def eventually(name, ready, **params):
    deadline = time.monotonic() + 5
    while not ready(call(name, **params)):
        if time.monotonic() >= deadline:
            raise TimeoutError(name)
        time.sleep(0.05)


def exercise():
    call("health", expected=401)
    call("login", {"username": "ada", "password": password}, 204)
    call("health", expected=204)
    assert call("getSession")["id"] == admin
    assert len(call("listUsers")) == 2
    project = {"key": "API", "name": "Contract"}
    pid = call("createProject", project, 201)["id"]
    call("createProject", project, 409)
    eventually("listProjects", bool)
    assert call("getProject", id=pid)["my_role"] == "admin"
    call("setMemberRole", {"role": "member"}, 204, id=pid, user=member)
    assert len(call("listMembers", id=pid)) == 2

    issue = call("createIssue", {"title": "Example", "project_id": pid}, 201)
    uid = issue["id"]
    eventually("listIssues", bool)
    assert call("getIssueByKey", key=issue["key"])["id"] == uid
    edit = {"version": issue["version"], "priority": "high", "due_date": "2030-01-01"}
    updated = call("editIssue", edit, id=uid)
    call("editIssue", edit, 409, id=uid)
    assigned = call("setAssignee", {"version": updated["version"], "user_id": member}, id=uid)
    eventually("getIssue", lambda row: row["version"] == assigned["version"], id=uid)
    eventually("listActivity", lambda rows: rows and rows[-1]["version"] == assigned["version"], id=uid)
    cleared = call("editIssue", {"version": assigned["version"], "priority": None, "due_date": None}, id=uid)
    eventually("getIssue", lambda row: row["version"] == cleared["version"]
               and row["priority"] is None and row["due_date"] is None, id=uid)
    call("createSubtask", {"title": "Child"}, 201, id=uid)
    eventually("listSubtasks", bool, id=uid)
    call("createComment", {"body": "Hello"}, 201, id=uid)
    eventually("listComments", bool, id=uid)
    call("removeMember", expected=204, id=pid, user=member)
    call("logout", expected=204)
    call("getSession", expected=401)
    assert covered == operations.keys(), operations.keys() - covered
    print(f"Verified {len(covered)} operations")


binary = str(Path(os.getenv("CARGO_TARGET_DIR", "target")) / "debug/kanri")
with tempfile.TemporaryDirectory() as directory:
    env = dict(os.environ, KANRI_DB_PATH=f"{directory}/test.db", KANRI_ADDR="127.0.0.1:0")

    def create_user(name):
        output = subprocess.check_output([binary, "create-user", name], env=env, text=True)
        return output.split()[2]

    admin = create_user("Ada")
    member = create_user("Lin")
    password = "temporary-test-password"
    with pexpect.spawn(binary, ["set-password", admin, "ada"], env=env, timeout=10) as cli:
        for prompt in ["New password:", "Confirm password:"]:
            cli.expect_exact(prompt)
            cli.sendline(password)
        cli.expect_exact("Password set.")

    with subprocess.Popen([binary], env=env, stdout=subprocess.PIPE, text=True) as server:
        try:
            base = server.stdout.readline().strip().split()[-1]
            exercise()
        finally:
            server.terminate()
