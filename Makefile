.PHONY: seed preview demo

DEMO_DB ?= kanri-demo.sqlite3
DEMO_ADDR ?= 127.0.0.1:8080
CARGO ?= cargo
CARGO_FLAGS ?= --locked

seed:
	KANRI_DB_PATH="$(DEMO_DB)" $(CARGO) run $(CARGO_FLAGS) -- seed-demo

preview:
	KANRI_DB_PATH="$(DEMO_DB)" KANRI_ADDR="$(DEMO_ADDR)" $(CARGO) run $(CARGO_FLAGS)

demo: seed
	$(MAKE) preview
