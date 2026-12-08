# Primitives and events

Two time primitives place things in time: the time point and the interval. An event is either one, carrying
data.

## Time

Time is discrete: an instant is an integer, a count of ticks, $T = \mathbb{Z}$, stored on 64 bits. Negative
instants are ordinary. The tick is an arbitrary time unit that the caller chooses: a second, a millisecond, a day,
one sample. The library never knows it: it only compares, shifts and subtracts instants.

## Time point

A time point is an instant without a duration: one tick $t \in T$.

<figure class="concepts-figure">
<svg viewBox="0 0 360 70" role="img" aria-label="A time line with ticks from 0 to 10, and a time point on tick 3." xmlns="http://www.w3.org/2000/svg">
  <!-- x = 30 + 30 t -->
  <g class="concepts-axis">
    <line x1="20" y1="40" x2="340" y2="40"/>
    <line x1="30" y1="36" x2="30" y2="44"/><line x1="60" y1="36" x2="60" y2="44"/>
    <line x1="90" y1="36" x2="90" y2="44"/><line x1="120" y1="36" x2="120" y2="44"/>
    <line x1="150" y1="36" x2="150" y2="44"/><line x1="180" y1="36" x2="180" y2="44"/>
    <line x1="210" y1="36" x2="210" y2="44"/><line x1="240" y1="36" x2="240" y2="44"/>
    <line x1="270" y1="36" x2="270" y2="44"/><line x1="300" y1="36" x2="300" y2="44"/>
    <line x1="330" y1="36" x2="330" y2="44"/>
  </g>
  <g class="concepts-tick-label" text-anchor="middle">
    <text x="30" y="60">0</text><text x="60" y="60">1</text><text x="90" y="60">2</text>
    <text x="120" y="60">3</text><text x="150" y="60">4</text><text x="180" y="60">5</text>
    <text x="210" y="60">6</text><text x="240" y="60">7</text><text x="270" y="60">8</text>
    <text x="300" y="60">9</text><text x="330" y="60">10</text>
  </g>
  <circle class="concepts-point" cx="120" cy="40" r="6"/>
  <text class="concepts-label" x="120" y="22" text-anchor="middle">t = 3</text>
</svg>
<figcaption>A time point at instant 3.</figcaption>
</figure>

## Interval

An interval is a time span with a duration of at least one tick. It is half-open: it holds its start and not its
end, $[s, e) = \{t \in T : s \le t < e\}$ with $s < e$. So $[0, 5)$ and $[5, 9)$ share no instant.

<figure class="concepts-figure">
<svg viewBox="0 0 360 70" role="img" aria-label="A time line with ticks from 0 to 10, and the interval from 5 to 9: closed at 5, open at 9." xmlns="http://www.w3.org/2000/svg">
  <!-- x = 30 + 30 t -->
  <g class="concepts-axis">
    <line x1="20" y1="40" x2="340" y2="40"/>
    <line x1="30" y1="36" x2="30" y2="44"/><line x1="60" y1="36" x2="60" y2="44"/>
    <line x1="90" y1="36" x2="90" y2="44"/><line x1="120" y1="36" x2="120" y2="44"/>
    <line x1="150" y1="36" x2="150" y2="44"/><line x1="180" y1="36" x2="180" y2="44"/>
    <line x1="210" y1="36" x2="210" y2="44"/><line x1="240" y1="36" x2="240" y2="44"/>
    <line x1="270" y1="36" x2="270" y2="44"/><line x1="300" y1="36" x2="300" y2="44"/>
    <line x1="330" y1="36" x2="330" y2="44"/>
  </g>
  <g class="concepts-tick-label" text-anchor="middle">
    <text x="30" y="60">0</text><text x="60" y="60">1</text><text x="90" y="60">2</text>
    <text x="120" y="60">3</text><text x="150" y="60">4</text><text x="180" y="60">5</text>
    <text x="210" y="60">6</text><text x="240" y="60">7</text><text x="270" y="60">8</text>
    <text x="300" y="60">9</text><text x="330" y="60">10</text>
  </g>
  <rect class="concepts-interval" x="180" y="35" width="120" height="10"/>
  <circle class="concepts-interval-start" cx="180" cy="40" r="5"/>
  <circle class="concepts-interval-end" cx="300" cy="40" r="5"/>
  <text class="concepts-label" x="240" y="22" text-anchor="middle">[5, 9)</text>
</svg>
<figcaption>The interval [5, 9) holds the instants 5, 6, 7 and 8, not 9: filled at its start, hollow at its
end.</figcaption>
</figure>

## Event

An event is a time point or an interval that carries data: an attribute and a value. The attribute says what is
measured or which state is described, such as the temperature or "door open"; the value is the measurement, such
as 21.5 degrees. A time point event is a pair $(t, v)$, an interval event a pair $([s, e), v)$, both under their
attribute. In a stream system the values of time points are of four types: boolean, integer, float and text.
