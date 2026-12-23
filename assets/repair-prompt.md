Repair nuvio-memento so that it works in Nuvio {version}.

nuvio-memento adds Japanese study tools to the player of Nuvio Desktop and leaves Nuvio's files alone: a Java agent wraps Nuvio's player bridge in memory, and a script is added to a copy of the player page. Everything it needs from Nuvio has a named flag, which is raised when that thing is gone.

## Raised flags

{flags}

## Versions

- Nuvio {version}: {place}. The packages of every version are on https://github.com/NuvioMedia/NuvioDesktop/releases
- Last Nuvio version the mod was seen working in: {works}
- nuvio-memento {own} on {system}

## Steps

1. {source}, and read its AGENTS.md. It has the build, the isolated test player and the rules for changes.
2. Clone https://github.com/NuvioMedia/NuvioDesktop and compare the tag of the last working version with the tag of {version}, starting at the files named by the flags. Done when you can say for every flag what Nuvio does now instead.
3. Change nuvio-memento to follow Nuvio, and keep the old way working next to the new one: people update Nuvio at different times.
4. Prove it in the real player. Done when no flag is raised and the player check from AGENTS.md passes, in {version} and in the last working version.
5. Install the repaired build with `target/release/nuvio-memento install` and tell me what changed in Nuvio and in nuvio-memento. Everybody else gets the repair with the next release, see Publishing in AGENTS.md. Ask me before you push or publish.
