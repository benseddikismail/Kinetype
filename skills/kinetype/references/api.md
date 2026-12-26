# Kinetype: kinetic typography videos in Python

One-page API for AI assistants. Install, write a Scene, render, then LOOK at a contact sheet and fix what is wrong.

## Workflow
1. Write scene.py (template below).
1b. `kinetype check scene.py` lists cut-off, overlapping, too brief or unreadable text, with fixes. Get it to "no problems found".
2. `kinetype sheet scene.py -n 24 --cols 6` and view out/<Scene>_sheet.png. Check overlap, contrast, empty stretches.
3. `kinetype render scene.py -q draft` while iterating, `kinetype render scene.py` for final 1080p60.

## Template
```python
from kinetype import *

class Demo(Scene):
    aspect = "16:9"          # "9:16" for shorts, "1:1", "4:5"
    background = Dust()      # colour string, "photo.jpg", "clip.mp4", or a background class
    look = [Vignette(0.4), Grain(0.25)]
    bpm = 120

    def construct(self):
        self.drums("stomp", volume=0.5)      # or self.music("song.mp3") which also sets bpm
        for w in ("This", "is", "how"):
            t = Text(w, size=230)
            end = self.time + self.beat / 2
            self.play(SlamIn(t, 0.22))
            self.wait_until(end)
            self.remove(t)
        self.set_background("white")
        self.fx(Shake())
        big = Text("STOMP", size=380, weight=900, color="ink")
        self.play(SlamIn(big, 0.3, scale=6, sound="impact"))
        self.wait(self.beat)
        self.transition(Whip(LEFT), background=Paper())
        note = Text("feels", "Caveat", 300, "#1d2a5b")
        self.play(Write(note))
        self.play(Draw(Underline(note, "red")))
        self.wait(1)
```

## Rules
- (0,0) is the centre, y grows DOWN, the short side is 1080 units (16:9 = 1920x1080, 9:16 = 1080x1920).
- `play` advances the clock by the longest animation. `run_time` is the total, stagger included. `overlap=s` starts the next call early.
- An entrance shows the element. Do not `add` it first. `add` shows without animation. Exits remove it.
- After `cut()` or `transition()` the screen is empty. Reuse an old element with `.copy()`.
- `set_background()` changes only the background. Set text colour for contrast ("ink" on light, "white" on dark).
- Sounds are automatic. Change with `sound="name"`, `sound=Sound("pop", pitch=1.3, volume=0.6)` or `sound=None`.
- Satisfying = land in 0.15 to 0.35 s, then hold. One word per beat. Save Shake/Flash for big moments.

## Elements
Text(text, font="Montserrat", size=170, color="white", weight=800, spacing=0, line_height=1, align="center", max_width=None)
Counter(0, "{:,.0f}"), Rect(w,h,color,radius=), Circle(r,color), Line(a,b,color,stroke=), Media(path,width,height,radius=)
Underline(target,color), Strike(target), Scribble(target), Highlight(target,color), Group(a,b).arrange(DOWN,gap)
Colour can be "#hex", a name (white black ink paper red orange yellow green mint cyan blue purple pink gray), Gradient(a,b,angle=), MediaFill(path)
Chainable: .move_to(x,y) .shift(dx,dy) .scale(k) .rotate(deg) .to_edge(UP) .next_to(other,DOWN,gap) .set(color=,x=,scale=,opacity=)
Style: .glow(r) .shadow() .outline(w,color,fill=None) .extrude(dx,dy,color) .echo()
Parts: t.words[0], t.chars[2:5], t.lines[1], t.find("phrase")
Emoji work in any text: Text("Ship it 🚀"). They are vectors; colour changes do not affect them.
Fonts included: Montserrat, Inter, Anton, Bebas Neue, Playfair Display, Space Grotesk, JetBrains Mono, Caveat, Dancing Script, Pacifico, Reenie Beanie, Sacramento, Cairo (Arabic)

## Animations
In: SlamIn PopIn FadeIn(t,UP) SlideIn(t,LEFT) DropIn RiseIn TypeOn Write(t,tool="pencil|pen|marker|chalk") BlurIn ZoomIn SpinIn FlipIn ExpandIn StretchIn Decode GlitchIn AssembleIn WaveIn WeightIn DrawOutline Draw(shape)
In, special: ImpactIn(t,tension=0.8,power=1) StampIn PileIn(t,material=) ReformIn(t,material=) SandIn GooIn NeonOn FlapIn
Out, special: ShatterOut(t,pieces=14,impact=(0,0),material=,floor=False) TumbleOut(t,material=) WreckOut(t) DustOut(t,wind=(1,-0.35))
Materials (bounce and collision sound): wood glass metal stone plastic rubber ceramic coin
Out: SlamOut PopOut FadeOut SlideOut SinkOut BlurOut FlipOut ExplodeOut CollapseOut ZoomOut GlitchOut TypeOff Unwrite
Emphasis: Pulse Jolt Wave Jump Recolor(t,color) WeightWave Flicker Spin CountTo(counter,value)   Endless: Float Wobble Ripple
Options: run_time, by="all|line|word|char", stagger, order="forward|backward|center|edges|random", ease, delay, sound
Property: self.play(t.animate.move_to(0,200).scale(1.2).set(color="red").timing(0.5, ease="back_out"))
  set() takes x y scale rotation opacity color weight tracking blur rot_x rot_y
Combine: Together(a,b,lag=0.1), Chain(a,b), Swap(old,new,style="roll|pop|slam|blur|flip|morph"), Morph(old,new)
Custom: Custom(t, lambda p,i,n: {"y": 100*(1-p)}, by="char")
Ease: linear smooth, {sine quad cubic quart quint expo circ back bounce elastic}_{in,out,in_out}, spring(0.5), bezier(a,b,c,d), steps(n)

## Transitions: self.transition(X(duration), background=...)
CrossFade Wipe(dir) ColorWipe(dir,color=) Push(dir) Whip(dir) ZoomThrough SpinThrough Iris Shutter Blocks Ink FlashCut GlitchCut BlurCut

## Effects: self.fx(X(amount, duration))
Shake Punch Flash Invert Chroma Glitch Shockwave Sparks Confetti (place with .at(x,y) or .at(element)). For `look`: Vignette Grain Scanlines Bloom Letterbox. FadeFrom FadeTo.

## Backgrounds
Solid(c) GradientBg(a,b,angle=,speed=) Radial(a,b) Dust() Aurora(base,c1,c2,...) Grid() Dots(bg,dot) Rays(a,b) Paper(color,lines=) MediaBg(path,dim=0.4,blur=,zoom=,speed=)

## Music and tuning
Scene settings: key="A minor", instrument="marimba", sound_pack="default|glass|arcade|cinematic|paper|toy|musical"
melody= on any animation plays one note per letter: PopIn(t, by="char", melody="up|down|arch|valley|walk|bounce|arpeggio|chime"), or steps [0,2,4], or "C4 E4 G4"
self.score("epic|dreamy|drive|playful", volume=0.5) generates backing music in the key and bpm; call again to change mood, score(None) stops it
m = self.music("song.mp3") listens: m.bpm m.key m.beats m.downbeats m.drops. Then self.to_beat() self.to_downbeat() self.to_drop()
React(t,"bass|mid|high|loudness","scale|y|rot|glow|chroma") and Equalizer(t) follow the song; they are endless, so add self.wait()

## Sounds
impact hit thud sub whoosh swish pop bubble click key typewriter tick snap ding sparkle riser glitch shutter scratch pencil pen marker chalk kick snare clap hat stomp taiko wood glass metal stone plastic rubber ceramic coin shatter crumble flap stamp neon sand gloop spacebar
Tuned (accept Sound(name, note="C4")): blip marimba kalimba pluck musicbox bass pad braam ding taiko

## Output
Demo().render("a.mp4") | .mov/.webm with transparent=True for overlays | .gif | .wav | quality="draft|low|medium|high|4k"

## No-code scenes
Stomp("Hey! This is *fast*\nnext phrase", music=None, media=[...]), HandwrittenNote("a _marked_ word"), Quote(text, author)
Captions(words, video=path, style="pop|box|word") with captions_from_whisper(json) or captions_from_srt(path)
