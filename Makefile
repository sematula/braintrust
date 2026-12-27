.PHONY: server web android docker test check

server:
	cd server && cargo loco start

web:
	cd ui && dx build --platform web --release
	mkdir -p server/ui
	rm -rf server/ui/dist
	cp -R ui/target/dx/braintrust-ui/release/web/public server/ui/dist || cp -R target/dx/braintrust-ui/release/web/public server/ui/dist

android:
	cd ui && dx bundle --platform android --release

docker:
	docker compose up --build

test:
	cargo test --workspace --exclude braintrust-ui

check:
	cargo check --workspace --exclude braintrust-ui
	cd ui && dx build --platform web --release
