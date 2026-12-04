# Author: Alpaslan Arslan (P4 Accounts, platform & time off)
# ShiftDeck API image: build every binary of the crate (API + dev tools such as
# the seed), then copy them into a slim runtime image.

FROM rust:1-bookworm AS build
WORKDIR /app
COPY Cargo.toml Cargo.lock ./
COPY build.rs ./
COPY migrations ./migrations
COPY src ./src
RUN cargo build --release --locked --bins \
 && mkdir /out \
 && find target/release -maxdepth 1 -type f -perm -u+x -exec cp {} /out/ \;

FROM debian:bookworm-slim
RUN apt-get update \
 && apt-get install -y --no-install-recommends ca-certificates \
 && rm -rf /var/lib/apt/lists/*
COPY --from=build /out/ /usr/local/bin/
ENV BIND_ADDR=0.0.0.0:3000
EXPOSE 3000
CMD ["shiftdeck-api"]
