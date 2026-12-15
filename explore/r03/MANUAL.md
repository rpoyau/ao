# a|Ω · Five worked boundaries

Generated with the R03 observer. Each source is a closed finite graph. Read along the arrows from the frozen cut to the next.

## Same current, different words

Two unit crossings and sixteen selected contact sites on each side. Every scalar total agrees. The first unequal motif stops prefix cancellation. Both chains survive, even where the comparison flux is zero.

```ao
field Origin at SELF:
    respool "ab" => next /between/first
    respool "ba" => next /between/second
field Boundary at SELF:
    unspool /between/first into a
    unspool /between/second into b
    cells a => observe leftCells
    cells b => observe rightCells
    flux a => observe leftFlux
    flux b => observe rightFlux
    current a => observe leftCurrent
    current b => observe rightCurrent
    respool a against b => next /between/difference
field Observer at SELF:
    unspool /between/difference into r
    flux r => observe net
    expose r => observe unmatched
```

| Boundary reading | Result |
|---|---|
| `Boundary.leftCells` | `16` |
| `Boundary.rightCells` | `16` |
| `Boundary.leftFlux` | `[1, 1]` |
| `Boundary.rightFlux` | `[1, 1]` |
| `Boundary.leftCurrent` | `2` |
| `Boundary.rightCurrent` | `2` |
| `Observer.net` | `[0, 0]` |
| `Observer.unmatched` | `["ab", "ba"]` |

Cut 0 (Origin) → Cut 1 (Boundary) → Cut 2 (Observer).

## Transport a repeated occurrence

The two a occurrences share a contact shape and carry distinct source occurrences. A relay binds a fresh delivery to the earlier one. The three source frames below describe the prepared history. The outer transport cuts are counted separately.

```ao
field Seed at SELF:
    respool "aΩa" => next /between/source

field Relay at SELF:
    unspool /between/source into received
    respool received => next /between/returning

field Listener at SELF:
    unspool /between/returning into received
    flux received => observe packet
    rate received => observe average
    expose received => observe spelling
```

| Boundary reading | Result |
|---|---|
| `Listener.packet` | `[1, 1, 1]` |
| `Listener.average` | `"1"` |
| `Listener.spelling` | `"aΩa"` |

Cut 0 (Seed) → Cut 1 (Relay) → Cut 2 (Listener).

## Read a rational from a boundary

The reference has 3 × 2 cells. Four positive and three negative unit contributions cross the comparison surface. One survives algebraically, so the reading is 1/6. The directed relation is an offer only. No physical return is inferred.

```ao
field Sources at SELF:
    respool 2/3 => next /between/incident
    respool 1/2 => next /between/retained

field Balance at SELF:
    unspool /between/incident into incoming
    unspool /between/retained into reference
    incoming --(RCD)--> reference => offer contact
    respool incoming against reference => next /between/remainder

field Lens at SELF:
    unspool /between/remainder into r
    cells r => observe support
    visits r => observe transport
    flux r => observe byFrame
    current r => observe signed
    expose r => observe result
```

| Boundary reading | Result |
|---|---|
| `Lens.support` | `7` |
| `Lens.transport` | `7` |
| `Lens.byFrame` | `[1]` |
| `Lens.signed` | `1` |
| `Lens.result` | `"1/6"` |

Cut 0 (Sources) → Cut 1 (Balance) → Cut 2 (Lens).

## Expose a common prefix

The right chain stays fixed. The left is read against it through h, e, l. The next two contacts disagree. Respool retains the unpaired lo and p, with both histories still available.

```ao
field Sources at SELF:
    respool "hello" => next /between/voice
    respool "help" => next /between/reference

field Compare at SELF:
    unspool /between/voice into voice
    unspool /between/reference into anchor
    respool voice against anchor => next /between/change
    expose voice => observe full

field Read at SELF:
    unspool /between/change into difference
    expose difference => observe remaining
    current difference => observe signed
    visits difference => observe traffic
```

| Boundary reading | Result |
|---|---|
| `Compare.full` | `"hello"` |
| `Read.remaining` | `["lo", "p"]` |
| `Read.signed` | `1` |
| `Read.traffic` | `9` |

Cut 0 (Sources) → Cut 1 (Compare) → Cut 2 (Read).

## Carry a cancelled boundary into a later comparison

At the inner boundary four positive and four negative contributions cancel. All eight visits remain distinguishable. A later comparison with a positive unit gives −1. This is a nested account, with no claimed fusion or new octave.

```ao
field Prepare at SELF:
    respool 4 => next /between/left
    respool 4 => next /between/right
    respool 1 => next /between/other

field Inside at SELF:
    unspool /between/left into left
    unspool /between/right into right
    respool left against right => next /between/inside

field Outside at SELF:
    unspool /between/inside into inner
    unspool /between/other into other
    current inner => observe balance
    visits inner => observe crossings
    respool inner against other => next /between/outer

field Surface at SELF:
    unspool /between/outer into result
    expose result => observe reading
    visits result => observe crossings
```

| Boundary reading | Result |
|---|---|
| `Outside.balance` | `0` |
| `Outside.crossings` | `8` |
| `Surface.reading` | `"-1"` |
| `Surface.crossings` | `9` |

Cut 0 (Prepare) → Cut 1 (Inside) → Cut 2 (Outside) → Cut 3 (Surface).

