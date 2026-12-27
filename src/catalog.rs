//! The built-in component catalog (from the app's component docs) and the
//! param checks `add_component` / `update_component` apply before placing:
//! hex colours `#RRGGBB[AA]`, positions 0–1, and the `notFound` error that
//! lists the known ids.

use crate::json::Value;

/// Built-in component ids, grouped by category (the categories of
/// `list_components {category}`).
///
/// The `ec`-pack ids (everything after the original 68) are painted by the
/// shared component pack in `assets/player.html` and `assets/editor.html`;
/// one block, kept byte-identical in both files.
pub const CATALOG: &[(&str, &[&str])] = &[
    (
        "title",
        &[
            "lowerThird", "titleCard", "quoteBox", "statBadge", "chapterCard", "typewriter",
            "textReveal", "splitTitle", "outlineTitle", "gradientTitle", "kickerTitle",
            "stampTitle", "verticalTitle", "underlinerTitle", "popWordsTitle", "ribbonTitle",
            "echoTitle", "neonSign", "magazineTitle", "verticalStack", "typeOnTitle",
            "glitchTitle", "sliceTitle", "curveTitle", "marqueeBand", "spotlightTitle",
            "countUpTitle", "multilineTitle", "quoteTitle", "labelStack",
            "glowTitle", "shadowTitle", "badgeTitle", "tickerTitle",
            "auroraHeadline", "chromeTitle", "neonUnderlineTitle", "splitFlapTitle",
            "glassTitle", "outlineShadowTitle", "gradientSweepTitle", "kineticStackTitle",
            "ribbonBannerTitle", "typewriterBlockTitle", "spotlightRevealTitle",
            "glitchSliceTitle", "curvedArcTitle", "countdownHeadline", "boldStatementTitle",
            "minimalKickerTitle", "magazineCoverTitle", "verticalMarqueeTitle",
            "dualToneTitle", "neonFlickerTitle", "embossTitle", "scatterTitle",
            "underlineDrawTitle", "badgeRibbonTitle", "cinematicTitle",
        ],
    ),
    (
        "caption",
        &[
            "captions", "kineticWords", "subtitleBar",
            "captionBox", "captionBounce", "captionSplit", "captionGradient", "captionNeon",
            "captionHandwrite", "captionTicker", "captionTimed", "captionArrow", "captionBracket",
            "captionPill", "wordByWord", "highlightSweep", "bubbleCaption", "underlineWords",
            "karaokeCaption",
            "captionGlowBar", "captionBoxedQuote", "captionSplitColor", "captionWave",
            "captionRise", "captionDrop", "captionTypeOn", "captionHighlightWord",
            "captionUnderline", "captionNeonFrame", "captionPillStack", "captionShadowText",
            "captionArrowTag", "captionBracketLine", "captionProgressDots", "captionTimer",
            "captionSpeakerTag", "captionTwoLine", "captionCenterBar", "captionEdgeFade",
            "captionKaraokeBar", "captionWordPop", "captionBoxOutline",
            "captionGradientText", "captionMinimal",
        ],
    ),
    (
        "graphic",
        &[
            "numberCounter", "calloutBox", "arrowPointer", "flowConnector", "linkNodes", "clickHighlight", "highlightMarker",
            "iconPop", "brandLogo", "progressBar", "spotlight",
            "circleShape", "imageOverlay", "shapeBadge", "dividerLine", "gaugeMeter", "badgePill",
            "neonPulse", "dataBars", "waveform", "countdownRing", "terminalPanel", "progressRing",
            "cornerFrame", "marqueeTicker",
            "ringSpinner", "concentricRings", "triangleBurst", "hexGrid", "diamondShape", "starburst",
            "dottedLine", "bezierArc", "spiralShape", "waveRibbon", "capsuleBar", "blobShape",
            "pieChart", "donutChart", "lineChart", "areaChart", "radarChart", "heatmapGrid",
            "scatterPlot", "stackedBars", "funnelChart", "ganttBars", "gaugeArc", "segmentedProgress",
            "sparkline", "bubbleChart", "scoreMeter", "comparisonBars",
            "phoneMockup", "browserWindow", "chatBubbleLeft", "chatBubbleRight", "notificationToast",
            "cursorClick", "keyboardKey", "searchField", "toggleSwitch", "checkboxTick",
            "sliderControl", "avatarStack", "ratingStars", "tooltipBox",
            "bounceBall", "pendulumSwing", "orbitDots", "rippleWaves", "pulseGrid", "equalizerBars",
            "squareOutline", "roundedSquare", "crossShape", "plusGrid", "lineGrid",
            "arcRings", "dashedCircle", "polygonShape", "pentagonShape", "octagonShape",
            "zigzagLine", "ladderShape", "fanShape", "crescentShape",
            "waterfallChart", "histogramChart", "boxPlot", "candlestickChart", "treemapGrid",
            "sankeyFlow", "chordDiagram", "bulletChart", "dumbbellChart", "slopeChart",
            "waffleChart", "radialBarChart", "progressStack", "latencyBars",
            "mobileTabBar", "listRows", "profileCard", "pricingCard", "calendarStrip",
            "clockFace", "batteryMeter", "signalBars", "wifiIcon", "playButton",
            "badgeCheck", "bellIcon", "menuIcon", "shareIcon", "downloadBar", "stepperDots",
            "spinningCube", "waveDots", "orbitTrail", "bouncingArrows", "rotatingTriangles",
            "flowingWaveLines", "spiralDots", "heartbeatLine", "radarSweep", "sonarBlips",
            "clockHands", "gyroscope", "cometTrail", "pulseRings", "pendulumBalls", "vortexSpiral",
            "particleTrail", "rotatingGear", "springCoil", "chevronFlow",
            "hexRing", "orbitRing", "dashedSquare", "cornerBrackets", "triangleStack",
            "diamondGrid", "starburstOutline", "dotMatrixShape", "arcSweep", "spiralCoil",
            "waveBars", "blobMorph", "capsuleOutline", "crosshairShape", "polygonBurst",
            "gearShape", "rippleCircle", "chevronBadge", "frameCorners", "lineBurst",
            "semicircleFan", "roundedTriangle", "concentricSquares", "zigzagRibbon",
            "pixelCluster",
            "areaStackChart", "barRaceChart", "bulletGraph", "candleStickMini",
            "chordFlowChart", "circularProgressChart", "columnCompareChart",
            "donutSegmentChart", "dotPlotChart", "dumbbellRangeChart", "funnelStageChart",
            "gaugeNeedleChart", "heatmapCalendar", "histogramBins", "lineForecastChart",
            "pieSplitChart", "radarSpiderChart", "sankeyRibbonChart", "scatterTrendChart",
            "sparklineMini", "stackedAreaChart", "treemapTiles", "violinPlot",
            "waterfallSteps", "wafflePercent",
            "appWindow", "authCard", "bottomSheet", "chatThread", "checkoutCard",
            "commandPalette", "cookieBanner", "dashboardTile", "datePicker",
            "dropdownMenu", "emailCard", "fileBrowser", "formField", "heroBanner",
            "kanbanCard", "loginCard", "modalDialog", "navBar", "notificationStack",
            "onboardingCard", "productCard", "progressToast", "searchResults",
            "sidebarMenu", "statTile",
            "orbitSparks", "pendulumWave", "bouncingDots", "rotatingSquares", "ringPulse",
            "cometHead", "spiralTrail", "waveformPulse", "particleFountain", "gearTrain",
            "springBounce", "radarPing", "glitchBlocks", "flowingDots", "ripples",
            "spinningTriangle", "heartbeatPulse", "vortexDots", "waveGrid", "trailLines",
            "clockSweep", "orbitingBalls", "scanBeam", "elasticBar", "confettiTrail",
            "dataTable", "dataTimeline", "dataKpiGrid", "dataScoreboard",
            "dataLeaderboard", "dataSchedule", "dataMatrix", "dataLegend",
            "dataSparkGrid", "dataRatioBar", "dataHeatRow", "dataCalendarHeat",
            "dataProgressList", "dataComparisonTable", "dataMetricCards",
            "dataGaugeCluster", "dataTrafficLights", "dataStepTimeline",
            "dataLiveTicker", "dataPollBars", "dataRankingList", "dataDonutGrid",
            "dataWaterfallList", "dataNetworkMap", "dataSummaryPanel",
        ],
    ),
    (
        "background",
        &[
            "ambientBackground", "gradientBackground", "meshBackground", "gridBackground", "particlesBackground",
            "gridWarp", "starfieldWarp", "bokehDrift",
            "auroraBackground", "grainBackground", "radialGlowBackground", "checkerboardBackground",
            "halftoneBackground", "topographicBackground", "silkBackground", "horizonBackground",
            "cityLightsBackground", "underwaterBackground", "lavaLampBackground", "nebulaBackground",
            "plaidBackground", "circuitBoardBackground", "paperTextureBackground", "marbleBackground",
            "foamBackground", "hexTunnelBackground", "vortexBackground", "confettiWallBackground",
            "prismBackground", "dotMatrixBackground",
            "auroraVeilBackground", "blueprintGridBackground", "bokehNightBackground",
            "canyonDuskBackground", "circuitPulseBackground", "cloudDriftBackground",
            "deepSpaceBackground", "desertDunesBackground", "fogMountainBackground",
            "forestMistBackground", "galaxySpiralBackground", "glassRefractionBackground",
            "halftoneSunBackground", "lavaFlowBackground", "lightRaysBackground",
            "neonCityBackground", "oceanWavesBackground", "paperGrainBackground",
            "prismLightBackground", "rainGlassBackground", "sandRippleBackground",
            "starfieldSlowBackground", "topoLinesBackground", "underwaterGlowBackground",
            "vaporwaveBackground",
        ],
    ),
    (
        "transform",
        &[
            "punchIn", "splitScreen", "pictureInPicture", "textBehindSubject", "cameraPan",
            "cameraShake", "dutchAngle", "zoomEase", "handheldSway", "orbitCamera", "tiltShift",
            "cameraBreathe", "cameraDrift", "cameraFloat", "cameraKick",
            "cameraOrbitTilt", "cameraPanLeft", "cameraPanRight", "cameraPushIn",
            "cameraRoll", "cameraShakeSoft", "cameraSway", "cameraTilt",
            "cameraWobble", "cameraZoomOut", "dutchSway", "focusPull",
            "parallaxPan", "perspectiveTilt", "shakeHandheld", "tiltOrbit",
            "zoomBreath", "zoomInSlow", "zoomOutSlow", "rotateStage",
            "stabilizeFloat",
        ],
    ),
    (
        "effect",
        &[
            "maskBlur", "vignetteDim", "glowPulse", "confettiBurst", "spotlightFollow", "scanLines",
            "filmGrain", "chromaticAberration", "lightLeak", "vignettePulse", "bloomHalo",
            "rainEffect", "snowEffect", "dustMotes", "fogLayer", "bokehBurst", "lensFlare",
            "prismSplit", "neonEdge", "scanSweep", "bloomRays", "retroTv", "shadowVignette",
            "colorWash", "duotoneStripes", "glitchBars", "focusRings", "speedLines",
            "anamorphicFlare", "bloomBurst", "chromaticEdge", "colorSplit",
            "digitalNoise", "duotoneWash", "filmBurn", "glitchScan", "grainyVignette",
            "haloGlow", "lensDistort", "lightSweep", "neonGlow", "pixelGlitch",
            "prismFringe", "scanlineOverlay", "shadowPulse", "softFocus", "sparkleDust",
            "strobeFlash", "thermalMap", "vignetteBreath", "waveDistort", "xrayEdge",
            "zoomBlurBurst",
        ],
    ),
    (
        "transition",
        &[
            "transitionCrossfade", "transitionDipToColor", "transitionSlide", "transitionWipe",
            "transitionZoomBlur", "transitionWhipPan", "transitionGlitch",
            "transitionPush", "transitionIris", "transitionBarnDoors", "transitionPixelate",
            "transitionFold", "transitionFlip", "transitionSpin", "transitionMosaic",
            "transitionClockWipe", "transitionDiagonalWipe", "transitionSplitWipe",
            "transitionZoomIn", "transitionZoomOut", "transitionShutter",
            "transitionWaterRipple", "transitionLumaFade",
            "transitionCircleReveal", "transitionSwipeUp", "transitionBlinds", "transitionBlurWipe",
            "transitionBandSwipe", "transitionCircleWipe", "transitionDiagonalSplit",
            "transitionFadeThrough", "transitionGridReveal", "transitionHexWipe",
            "transitionInkSpread", "transitionLineWipe", "transitionMosaicFlip",
            "transitionPageTurn", "transitionPixelDissolve", "transitionRadialWipe",
            "transitionRippleWipe", "transitionShapeWipe", "transitionSlideStack",
            "transitionSmear", "transitionSplitCurtain", "transitionStaggerBars",
            "transitionStarWipe", "transitionSwipeLeft", "transitionSwipeRight",
            "transitionTunnel", "transitionWaveWipe", "transitionZoomPush",
            "transitionBlindsReveal",
        ],
    ),
    (
        "lottie",
        &[
            "lottieLowerThird", "lottieSectionTitle", "lottieChapterCard", "lottieSubscribe",
            "lottieArrowFlow", "lottiePulseRings", "lottieBarReveal", "lottieConfetti",
            "lottieCheckmark", "lottieTextPop",
            "lottieSocialHandle", "lottieEmphasisBurst", "lottieCountdown", "lottieLogoReveal",
            "lottieArrowBurst", "lottieBadgePop", "lottieBellRing", "lottieBoltStrike",
            "lottieBubbleRise", "lottieCheckDraw", "lottieCircleGrow",
            "lottieConfettiRain", "lottieCursorMove", "lottieDotWave",
            "lottieEnvelopeOpen", "lottieGearSpin", "lottieHeartBeat", "lottieLineDraw",
            "lottieLoadingDots", "lottieLockOpen", "lottieMailSend", "lottiePinDrop",
            "lottieProgressRing", "lottieRocketLaunch", "lottieSearchScan",
            "lottieStarTwinkle", "lottieThumbsUp", "lottieToggleSwitch", "lottieWaveHand",
        ],
    ),
    // Whole scenes acted by the project's cast (settings.cast), directed from
    // a transcript authored with turns.
    ("scene", &["conversation", "story"]),
    // Showpieces: the remembered moments of a short, on one spring-based
    // motion core, word-locked (params.at) and fitted to the frame.
    (
        "showpiece",
        &[
            "heroTitle", "kineticType", "odometer", "statBars", "screenTour",
            "chatStream", "particleText", "physicsTags", "globeArcs", "deviceShowcase",
            "videoClip",
        ],
    ),
];

pub fn all_ids() -> Vec<&'static str> {
    CATALOG.iter().flat_map(|(_, ids)| ids.iter().copied()).collect()
}

pub fn exists(component_id: &str) -> bool {
    // codeOverlay_<slug>: an arbitrary drawing component whose params.code is
    // a JS function body (ctx, W, H, time, localTime, params, words) — the
    // AI defines any visual the built-in kinds do not cover.
    if component_id.starts_with("codeOverlay_") && component_id.len() > "codeOverlay_".len() + 2 {
        return true;
    }
    // Code overlays (codeOverlay_<slug>) and user templates
    // (userTemplate_<slug>) are project-local and always accepted.
    component_id.starts_with("codeOverlay_")
        || component_id.starts_with("htmlOverlay_")
        || component_id.starts_with("scene3d_")
        || component_id.starts_with("map_")
        || component_id.starts_with("userTemplate_")
        || component_id.starts_with("shape_")
        || component_id.starts_with("image_")
        || component_id.starts_with("text_")
        || component_id.starts_with("bg_")
        || all_ids().contains(&component_id)
}

pub fn category_of(component_id: &str) -> Option<&'static str> {
    CATALOG
        .iter()
        .find(|(_, ids)| ids.contains(&component_id))
        .map(|(cat, _)| *cat)
}

/// How to make characters and conversations — returned by list_components so
/// an agent learns the workflow from the tool itself.
pub const HOW_TO: &str = "Characters: decide them once per project with apply_edits [{tool: set_project_settings, arguments: {cast: {host: {name: 'Host', kit: 'editorial', hair: 'bob' | 'short' | 'long' | 'curly' | 'bun' | 'bald' | 'hijab', beard?: 'full' | 'long', outfit?: 'blazer' | 'hoodie' | 'tshirt' | 'robe' | 'dress', hat?: 'turban' | 'fez' | 'cap', shoes?: 'sneaker' | 'boot' | 'slipper', age?: 'child' | 'adult' | 'elder', glasses?: true, hatColor, shoeColor, accentColor, skinColor, hairColor, jacketColor, shirtColor, pantsColor}}}}]; a member set to null leaves. Conversations (podcast, interview): 1) author_transcript {turns: [{speaker: 'host', text, gap?}], language} — the speaker is a cast name, a negative gap overlaps the previous line; 2) synthesize_speech {lang, voices: {host: 'F1', guest: 'M1'}}; 3) add_component conversation {seats: [{cast, role?}], title?, subtitle?, liveLabel?} plus kineticWords for captions. Gestures, listening, looks, lower thirds and the camera edit come from the speakers. Stories: the same cast and turns, then add_component story {scenes: [{startLine, set: 'park', cast: [{cast: 'host', enter: 'left'}], actions?: [{line, type: 'handshake', a, b}]}]} — see list_components {componentId: 'story'}. Deliver with export_html (player) and render_video (MP4). One character anywhere: a codeOverlay_<slug> whose params.code calls sw.character(ctx, {cast: 'host', x, y, scale, pose, pointAt, emotion}). list_components {componentId} gives a component's params.";

/// How a map is written (`map_<slug>`, set_map).
pub const MAP_DOC: &str = "A map of the world's countries (Natural Earth 1:50m, public domain) drawn into the frame, made with set_map {name, map, at?, until?}. params.map is data: {projection: 'mercator' (the web map: Greenland looks as big as Africa) | 'equalEarth' (every country at its true size), ocean, land, border, borderWidth, graticule: {every (degrees), color, width} | false, camera: {center: [lon, lat], zoom (1: the world's width fills the frame's width)}, countries: [{id: an ISO A3 code (TUR, GRL, COD, USA...), fill, stroke, strokeWidth, opacity, glow: true, label: true (the Turkish name) | 'text', labelColor, labelSize}], moves: [{id, country (ISO A3), to: [lon, lat], fill, stroke, opacity, glow, label}] (a copy of the country carried over the globe to put its centre at to, keeping its true size: on a Mercator map it shrinks towards the equator and grows towards the poles; progress 0 is the country at home, animate progress to 1), labels: [{id, at: [lon, lat], text, size, color, weight, opacity}], animate: [{target: 'camera' | a country's id | a move's id | a label's id, at: a word id (when it is spoken) | seconds into the scene, duration (1), ease: easeInOut | easeOut | easeIn | linear | backOut, to: {center, zoom, opacity, progress}}]}. A zoom changes by ratio, so 1 to 8 feels even all the way. Names are drawn in Outfit with the page's fonts, so İ ı ğ ş are right. Nothing moves by itself: every frame follows from the film's time. Look at it with preview_frames before rendering.";

/// How a 3D scene is written (`scene3d_<slug>`, set_scene3d / update_scene3d).
pub const SCENE3D_DOC: &str = "A 3D scene drawn with three.js into the frame, made with set_scene3d {name, scene, at?, until?} and changed with update_scene3d. params.scene3d is data, not code: \
{background: '#0E1116' (null: transparent, laid over what is drawn under it), fog: {color, near, far}, environment: 'studio' (a studio's light, for reflections on metal and glass), \
camera: {fov (35), position [x, y, z] (0, 1.6, 7), target [x, y, z] (0, 1, 0), orbit?: {radius, height, from (deg), speed (deg per second)}}, \
lights: [{type: ambient | hemisphere | directional | point | spot, color, intensity, position, target, shadow: true, shadowArea}] (default: a sky light and a sun with shadows), \
ground: {color, size, y, shadowOnly: true (only the shadows, over a background)}, \
objects: [{id, type, position, rotation (degrees about x, y, z), scale, material: {color, metalness, roughness, emissive, emissiveIntensity, opacity, wireframe, flat, unlit, map (an image path)}, spin: [x, y, z] degrees per second, float: {amount, speed} (bobbing), shadow: false, visible, children: [objects]}], \
animate: [{target: 'camera' | an object's id, at: a word id (when it is spoken) | seconds into the scene, duration (0.8), ease: easeInOut | easeOut | easeIn | linear | backOut | spring, to: {position, rotation, scale, opacity, target, fov}}]}. \
Types: box {size [w, h, d], radius (rounded edges)}, sphere {radius}, cylinder {radius, radiusTop, height}, cone {radius, height}, torus {radius, tube}, capsule {radius, length}, plane {size [w, h]}, \
text {text (\\n for lines), height (of a line), color, weight, font, background, padding, radius, align, billboard (always faces the camera), onTop (drawn over whatever stands in front of it)} set with the page's own fonts so İ ı ğ ş are right, \
image {src (import_image's path), height | width} and phone {height (3), color (the body), screen (an image path: filled like cover), screenColor}, group {children}. \
Lengths are the scene's own units, y is up, a person is about 1.7 tall. Steps of one target run in the order they start, each from where the one before left off: a camera can push in on one word, swing round on the next. \
Nothing moves by itself: every frame follows from the film's time, so it renders the same however often it is drawn. The scene sits under the captions and HTML scenes; z orders it among the canvas components. \
Look at it with preview_frames before rendering; a scene that paints nothing means there is no WebGL in the browser.";

/// The params of the components whose shape an agent cannot guess.
pub fn params_doc(component_id: &str) -> Option<&'static str> {
    if component_id.starts_with("codeOverlay_") {
        return Some("Pictures: put the path import_image returned in a param ({image: 'media/shot.png'}) and draw it with sw.image(ctx, params.image, x, y, w, h, {radius, fit: 'cover' | 'contain', focus: {x, y}, zoom, shadow, stroke}) (px; false until loaded) — a path written inside the code string is not embedded on export. params.code: a JS function body run every frame as (ctx, W, H, time, localTime, params, words, sw). sw is the drawing toolkit plus the frame (both listed beside these notes, under toolkit and frame). sw.character(ctx, {cast?, kit?, x, y (px or 0..1), scale, pose: idle | present | point | wave | celebrate | think | explain | shrug | thumbsUp | hold | walk | 'auto' | [[t, pose], ...], emotion: neutral | happy | excited | thinking | surprised | focused | sad | confident, pointAt: {x, y} | component id, pointAmount, lookAt: {x, y} | component id | 'viewer' | 'speaker', headTurn, facing, view: 'front' | 'side' (profile), seated, crouch (0..1), stoop (0..1), heightScale, bag, hideArm, prop: 'mug' | 'phone' | 'tablet' | 'book', label, floating, distant}) returns {fingertip, head, feet, ...}. A figure stands on something: y is its hips, its feet are 170 x scale below; draw the floor, deck or step under them and declare it with sw.ground(ctx, y | {y, x, w} | {y, bottom}) (sw.scenery declares its own), or preview_frames reports it standing on nothing, too small to read, or with its head painted over; floating: true is for one that swims, flies or falls, distant: true for one meant as a far-off figure. sw.svgLayers(ctx, layers, {viewBox, box}), sw.layout, sw.follow, sw.fx.rays | glow | dust | sparkle | ink(ctx, {...}), sw.scenery(ctx, spec, {W, H, time}). A place with depth: const s = sw.space(ctx, {horizon, front, depth, camera: {x, zoom}, light, haze}) gives a ground running back to a horizon in three directions (x across, z back, y up, in scene pixels at the front line); s.sky(colors), s.floor({color, lines}), s.box({x, z, w, d, h, color}), s.stairs({x, z, width, steps, rise, run, dir: 'back' | 'right' | 'left'}) -> {step(i), top}, s.wall({x, z, w, h, color}), s.quad([[x, z, y], ...], color), s.thing({x, z, y}, (ctx, p) => ...) and s.figure({x, z, y, ...character options}) describe what stands in it — a figure on a tread is s.figure({...st.step(3), scale}) — and s.paint() draws it all far to near, each thing as large as its distance makes it, with a shadow under every figure. Real solids: sw.solid(ctx, {camera: {yaw, pitch, distance, target: [x, y, z], fov}, light: {yaw, pitch, ambient}, ground: {color | 'shadow'} | false, things: [{shape: 'box' | 'sphere' | 'cylinder' | 'cone' | 'torus' | 'plane', size, at: [x, y, z], turn: [x, y, z], color, shine} | {obj: 'OBJ text', at, turn, scale, color}], box: {x, y, w, h}}) draws three-dimensional shapes with light and shadows through a camera that can go round them (turn the camera or a thing with time), in the scene's own units with y up; ground: {color: 'shadow'} lays only their shadows over what is already drawn; it returns {ok, project([x, y, z]) -> {x, y}} to put a label or a figure where a thing is. Declarative alternatives: params.svgLayers + viewBox + box, params.scene (node list).");
    }
    if component_id.starts_with("htmlOverlay_") {
        return Some("A scene drawn by the browser: params.html (markup; SVG inline is fine) and params.css, laid over the canvas in a box 1080 px wide and as tall as the frame's shape gives (1920 for 9:16), under the captions. Use it where layout and type are the point — cards, lists, tables, a UI, a diagram in SVG — and CSS animation for the motion. Time is the film's: every animation is paused and set to the frame being drawn, so write ordinary @keyframes with animation-fill-mode both. An animation that moves an element by transform replaces the element's own transform while it runs and after it ends (both): put the placement (centring with translate(-50%), a rotation) on a wrapper and animate the child, or the element jumps out of place. An animation runs from the start of the scene; an element with data-at=\"w12\" is hidden until that word is spoken and its animations (and its children's) run from that word; data-until=\"w20\" hides it again. A hidden element still takes its place in the layout: two elements that take turns in the same spot (a switch on, then off) are positioned absolutely, or the second lands under the first. Custom properties for calc(): --t (seconds into the scene), --p (0..1 through it), --since on a data-at element, and the theme as --paper, --ink, --accent, --accent2, --accent-ink. The browser's default styles are removed: headings, <b>, lists, tables and buttons carry no look of their own, so style everything the scene shows. Scripts do not run and CSS transitions are off (a frame must not depend on the one before). Stays above every canvas component and under the captions; zIndex orders HTML scenes among themselves. params.captionColor (#RRGGBB) gives the captions the scene's colour while it is on show: the spoken word in it, the other words in a light tint, and the scene gets --caption-band (a dark shade), --caption-base and --caption-word to paint its own caption band with (background: var(--caption-band, #111)). Pick it from the scene's palette. Put imported pictures in the markup as <img src=\"media/shot.png\"> — the path is embedded on export. For particles, physics or per-frame drawing use a codeOverlay_<slug> instead.");
    }
    if component_id.starts_with("map_") {
        return Some(MAP_DOC);
    }
    if component_id.starts_with("scene3d_") {
        return Some(SCENE3D_DOC);
    }
    match component_id {
        "conversation" => Some("A podcast / interview studio acted by the project's cast and directed from a transcript authored with turns. params: seats [{cast (a settings.cast name, also the speaker id), role?, color? (#hex), name?}] (1-6), title?, subtitle?, liveLabel? (e.g. 'LIVE'), camera?: 'auto' (close-ups on long lines, wide on reactions) | 'wide', lowerThirds? (default true: name and role the first time a seat speaks), intro? (default true: the title band slides in). Seats lay out for portrait and landscape. Pair with kineticWords {speakerColors?: {cast: '#hex'}} for captions."),
        "story" => Some("A story acted by the project's cast on illustrated sets, directed from a transcript authored with turns (a speaker with no character in a scene is a narrator). params: scenes [{start (s) | startLine (index of a spoken line) | startWord (word id) — the first scene starts at 0; set: room | office | street | park | cafe | studio, or a place described from parts {theme: 'sand' | 'verdant' | 'stone' | 'modern', inside?: true, floor? (0..1), sun? / moon? / clouds? / hills? / path?: false, frame?: true (ornamental border), colors?, pieces: [{part, x (0..1 centre), w?, h? (0..1 of the short side), layer?: 'far' | 'mid' | 'front', color?}]} — outdoor parts wall, gate, tower, dome, minaret, house, stall, tree, cypress, palm, flowers, well, banner; indoor parts arch, column, divan, rug, lamp, shelf, table, curtain; furnishings with color / color2 and shapes: table (legs 1..8, shape rect | round, legStyle straight | turned | curved, cloth), chair (back true | false | 'high', legs, facing), vase (shape classic | slim | fat | amphora | jug | bottle | cylinder, pattern band | stripes | dots | zigzag | none, flowers, flowerColors, flowerShape daisy | tulip | round), plant (kind leafy | cactus | tree | flowering, colors), bowl (fruit, fruitColors), lantern, candle (count), chest (shape flat | round), books (count, colors), teapot, cup (shape tulip | mug | cup); a piece stands on another with on: 'table' (part name or piece index) or moves with y (negative up); an object library placed the same way (w / h stretch it, color / color2, flip; wall things hang from top) — kitchen and food: cauldron, pan, kettle, samovar, coffeepot, jar, basket, bread, ringbread, cheese, watermelon, grapes, pomegranate, apple, pear, lemon, orange, fishplate, plate, tray, bottle, honeypot, sack, pumpkin, cake, mortar; furniture: bed, cradle, wardrobe, cupboard, desk, lowtable, cushion, bench, armchair, sofa, throne, screen, mirror, coatstand, grandfatherclock, wallclock, picture, lectern, shelfwall; lights and decoration: candlestick, oillamp, chandelier, hanginglantern, kilim, globe, hourglass, birdcage, parasol, window, door, fireplace, stove, brazier, bust, trophy, crown, coins, key, vaseflowers; tools and crafts: anvil, hammer, chopblock, shovel, rake, pitchfork, broom, bucket, barrel, crate, ladder, wheelbarrow, spinningwheel, scales, rope, saw, toolbox, wateringcan, loom; learning and writing: scroll, hangingscroll, inkwell, openbook, telescope, map, abacus, chalkboard, easel, astrolabe; music: drum, oud, framedrum, harp, trumpet, bell, gramophone, piano; outdoors: fountain, signpost, lamppost, fence, haystack, cart, wheel, rock, bush, stump, logpile, mailbox, birdhouse, scarecrow, tent, campfire, rowboat, anchor, sunflower, beehive, doghouse, wellhouse; toys: ball, kite, top, doll, rockinghorse, blocks; modern things: laptop, tv, radio, monitor, desklamp, fridge, washingmachine, bicycle, suitcase, trashcan, floorlamp, phone, clock, guitar, umbrellastand; night?; colors?; view?: 'front' (default) | 'side' (everyone in profile) | 'auto' (profile while walking or acting together, front otherwise) — also per cast member and on the story params; cast: [{cast, x? (0..1), enter?: 'left' | 'right', exit?: 'left' | 'right', seated? (at a café table in the cafe set, or with table: true), prop?: 'mug' | 'phone' | 'tablet' | 'book', facing?, scale?}]; moves?: [{line | at, cast, x}]; actions?: [{line | at, offset? (s after it), type: 'handshake' | 'give' | 'hug' (shoulder to shoulder from the front, face to face in profile) with a and b, or 'drop' (a's thing falls from the bag and stays on the floor) | 'pickup' (a walks over, crouches and takes it) with a and prop}]; items?: [{prop, x}] (things already on the floor); cast entries also take bag: true; title? (a card as the scene opens); camera?: 'auto' | 'wide'; bubbles?: true (speech bubbles with the speaker's name; or bubbles: true on the story for every scene); crowd?: {count, walkers (0..1 of them walking through), outfits?, hats?, colors?, scale?, seed?, view?} (extras without lines); effects?: [{type: 'rays' | 'glow' | 'dust' | 'sparkle' | 'ink', start | line | word, offset?, duration? | end?, x, y (0..1), r? / size? / length? / w? / h? (0..1 of the short side), angle?, spread?, count?, color?, grow? (s, ink), layer?: 'back'}]}]. Characters walk in and out, face whoever they talk to, act their own lines, look at the speaker; the camera eases toward the speaker; scenes dip through black. Pair with kineticWords for captions."),
        _ => None,
    }
}

/// What every renderer reads from params, generated from the renderers
/// themselves by tools/param-docs.js (never edited by hand).
const PARAMS_JSON: &str = include_str!("assets/component-params.json");

fn params_table() -> &'static Value {
    static TABLE: std::sync::OnceLock<Value> = std::sync::OnceLock::new();
    TABLE.get_or_init(|| Value::parse(PARAMS_JSON).unwrap_or_else(|_| Value::obj()))
}

/// The drawing toolkit a code overlay receives as `sw`: every function with
/// its parameters and the comment above it, generated with the params table.
const TOOLKIT_JSON: &str = include_str!("assets/toolkit-api.json");

fn toolkit_table() -> &'static Value {
    static TABLE: std::sync::OnceLock<Value> = std::sync::OnceLock::new();
    TABLE.get_or_init(|| Value::parse(TOOLKIT_JSON).unwrap_or_else(|_| Value::obj()))
}

/// What `sw` adds for the frame being drawn, on top of the toolkit's functions.
pub const FRAME_DOC: &str = "sw also carries the frame: W, H (the 1080-wide drawing space), time (seconds on the timeline), localTime (since this component started), dur (its length), prog (0..1 through it), enter (eased 0..1 over its first moments), words [{id, text, start, end, speaker?}], wordStart(id) (when a word is spoken, seconds; null if cut), since(from, d) (0..1 over d seconds after a moment — since(wordStart('w12'), 0.4) moves something in on that word), theme {paper, ink, accent, accent2, accentInk}, safe (the safe area box), boxes and boxOf(id) (where the other visible components are), cast, speakerAt(t), and character / svgLayers / drawScene with the stage already filled in.";

/// Params the shared chain applies to every component, whatever its id.
pub const SHARED_PARAMS: &[&str] = &["position", "animate", "zIndex", "bleed"];
/// Params that turn any component into a drawing of its own (see HOW_TO).
const DRAWING_PARAMS: &[&str] = &["code", "scene", "svg", "svgLayers", "box", "viewBox", "preserveAspectRatio"];

pub const ANIMATE_IN: &[&str] = &["fade", "rise", "drop", "pop", "zoom", "slideLeft", "slideRight"];
pub const ANIMATE_OUT: &[&str] = &["fade", "sink", "rise", "shrink", "slideOut"];

const SHARED_DOC: &str = "Every component also takes: position {x, y} (0-1 of the frame, the component's centre), animate {in: fade | rise | drop | pop | zoom | slideLeft | slideRight, out: fade | sink | rise | shrink | slideOut, duration (s, default 0.4)} (no animate = it appears and leaves at once), bleed: true when it is meant to run to or past the frame's edge (a strip scrolling across, something flying in), so preview_frames does not report that, and on the edit itself zIndex (higher paints on top) keyframes [{time (s on the timeline), x, y, scale, opacity}] for motion, and formats {\"16:9\": {params? (merge patch), position?, hidden?}} — how it differs when the film renders in another frame shape (render_video / preview_frames {format}; an HTML scene's box is then 1080 wide and as tall as that shape gives, so give it its own html/css there). Colours are #RRGGBB or #RRGGBBAA; sizes are pixels in a 1080-wide drawing space.";

/// What a built-in component draws, in a line, where the catalog docs say.
pub fn draws(component_id: &str) -> Option<&'static str> {
    params_table().get(component_id)?.get("draws")?.as_str()
}

/// How to design a film rather than fill a template — returned by
/// list_components, so the workflow reaches an agent with the catalog.
pub const DESIGN_HOW_TO: &str = "Design the film scene by scene; do not line up stock components over one background. A recurring format starts with start_from_template {template, sections [{beat, text}]} on a fresh project (open_project {path, create: true}): it lays out the beats, captions and music and returns the storyboard each scene is built from. 0) A short is held by its moments: one focal point per scene, at most about five words of on-screen text per line, every line readable in under two seconds, the hook in the first two seconds (never open on a logo), each beat landing on the word that says it, a hold of at least 1.5 s on a number or the closing call, and two or three showpiece moments per short rather than one in every scene. Showpieces (list_components {category: 'showpiece'}) are built for those moments: heroTitle, kineticType, odometer, statBars, screenTour (a real screenshot from import_image {page}), chatStream, particleText, physicsTags, globeArcs, deviceShowcase and videoClip (footage from import_video, e.g. an AI-generated clip); lock each to its word with params.at = the word id. They move on springs and fit their text to the frame; a scene you write yourself should too: sw.spring, sw.stagger, sw.fit, sw.number (grouped per language: tr 5.000.000), sw.upper (tr i → İ). Never choose a background or decoration because it is there: every picture in the frame comes from the story (its screenshot, its footage, its data, a picture made for it) and you can say why it is there — write the reason for each choice (palette, each scene's background, each transition, each sound) down before building, and drop a choice that has none. Give each section its own background on the Scenes track, made for what that section says; a frame that is a line of text on a plain backdrop reads as empty on a phone (preview_frames lists those under sparse). Check every line of text in the film's language on the preview sheet: letters such as İ ı ğ ş must be in the same face as the rest of the word, and no text may touch the frame's edge. A narration recorded or made elsewhere comes in with import_audio {file} (a voice is timed to the transcript with align_transcript), never by editing project.json. 1) Plan: split the transcript into scenes (a few words to a sentence each) and give each its own layout, focal element and motion; decide the theme once (set_theme) and reuse two or three colours and one type scale. 2) Build each scene: components for the standard parts (list_components {componentId} lists every param its renderer reads, with defaults); for anything else draw it yourself: add_component codeOverlay_<slug> with params.code, a JS function body run every frame as (ctx, W, H, time, localTime, params, words, sw) in a 1080-wide space — sw has easing (easeOut, easeInOut, backOut, spring, bounce, stagger), fit, number, upper, balance, text, svgLayers, drawScene, character, image and the frame's safe area and other components' boxes; see list_components {componentId: 'codeOverlay_x'}. Where layout and type are the point (cards, lists, a UI, an SVG diagram) write it as HTML and CSS instead: htmlOverlay_<slug> with params.html and params.css, its CSS animations set to the film's time and its elements gated on words with data-at; see list_components {componentId: 'htmlOverlay_x'}. A film told in HTML scenes is laid out in one step with set_scenes {css, scenes [{name, at (word id), html, css?, lead?}]}: each scene runs from its word to the next one's, cuts go onto the music's beat, and calling it again with the whole list replaces them. Put content (copy, colours, numbers, image paths) in params and read it from params, so update_component can change it. 3) Move: give every placed element animate {in, out}; stagger starts on the words that introduce them ({wordId}); put a transition* component across each scene change, picked from what the cut means and not repeated by habit (push: the next step; zoom in: into an example; zoom out: to the big picture; iris: focus on one thing; slide: a piece added; slow crossfade: a slowing down or a contrast; dip to the backdrop colour: a breath before a summary; a hard cut on the beat: energy), and keep entrances calm — one spring, no bounce, glow or burst unless the moment is the point and a camera component (punchIn, cameraPushIn, zoomEase, cameraPan) inside a scene that would otherwise sit still; keyframes [{time, x, y, scale, opacity}] move one element. 4) Show the real thing: import_image {page: url} screenshots a web page and {file} / {url} bring a picture in; show it with imageOverlay {src} or sw.image, and pan across a screenshot with focus and zoom. 5) Sound: apply_edits add_music {mood: calm | wonder | drive} lays generated music under the whole film, ducked wherever someone speaks; add_sound {kind: whoosh | impact | pop | rise | tick | shimmer, start: {wordId}} puts an effect on the word where something arrives, hits or is revealed — a few, on the moments that matter; never one per scene change (the same whoosh nine times is noise). gainDB trims either. 6) Look: preview_frames returns one sheet of the film's moments plus problems (off the frame, painted nothing, threw, a piece spilling out of its card or pressed against the card's border) and overlaps, all measured from the pixels. With elements: true it also lists each piece an HTML scene shows as {what, x, y, w, h} in the scene's own 1080-wide pixels: settle an alignment, a gap or a margin by comparing those numbers. Then review every frame as an art director before anyone else sees it: one alignment system per scene (at the margin or centred, never drifting) and balanced weight; every number or label on or directly under the thing it names, never ambiguous between two; no text on a line, a picture's subject or other text; type at least about 40 px with enough contrast; the same margins and type scale across scenes; and each picture saying what the voice says at that moment. Open the sheet, fix what is wrong or dull with update_component {instanceId, params} (apply_edits returns the ids it created), and look again. Render with render_video only when the sheet looks designed: it runs as a task, so check it with get_task {taskId, waitSeconds} while you go on. Before rendering a film with music, apply_edits snap_cuts_to_beats puts every scene change on the beat. Warnings on an edit name any param the component does not read: such a param changes nothing on screen. 7) Finish: set_theme {look} lays one finish over every frame of the picture so it reads as filmed, not rendered (captions, titles and HTML scenes stay exact on top). Pick it from the story: film for a photographed look, golden for warmth and endings, monochrome for memory or a document, silent for the past, storybook / paper / ink for hand-made worlds (paper and ink hold each drawing for two frames), vhs for home tape, glossy for a product, scope for widescreen bars on a 16:9 film. Tune it with overrides ({look: {preset: 'film', grain: {amount: 0.06}}}); keep every device subtle — none should be noticed on its own — and keep the subject readable through it. The print tone already lifts the blacks and rolls the highlights off, so the scene needs no pure black or pure white of its own. Glow belongs to real light sources: raise bloom.threshold instead of glowing everything. Motion blur (shutter {angle: 180, samples: 8}) is for films with fast moves (whips, impacts, things passing); it multiplies render time where something moves. Look again with preview_frames after setting it.";

/// The keys a built-in component's renderer reads (None for project-local
/// ids such as codeOverlay_<slug>, whose params are their own).
pub fn param_keys(component_id: &str) -> Option<Vec<&'static str>> {
    let keys = params_table().get(component_id)?.get("keys")?.as_array()?;
    Some(keys.iter().filter_map(Value::as_str).collect())
}

/// `list_components {componentId}`: what the component draws, every param
/// its renderer reads with the default where the code has one, the keys of
/// its array params, the shared params, and the notes written for it.
pub fn describe(component_id: &str) -> Value {
    let mut r = Value::obj();
    r.set("componentId", Value::str(component_id));
    r.set("category", Value::str(category_of(component_id).unwrap_or("code")));
    let entry = params_table().get(component_id);
    if let Some(draws) = entry.and_then(|e| e.get("draws")).and_then(Value::as_str) {
        r.set("draws", Value::str(draws));
    }
    if let Some(keys) = entry.and_then(|e| e.get("keys")).and_then(Value::as_array) {
        let defaults = entry.and_then(|e| e.get("defaults"));
        let mut params = Value::obj();
        for key in keys.iter().filter_map(Value::as_str) {
            let mut one = Value::obj();
            one.set("type", Value::str(param_type(key)));
            if let Some(d) = defaults.and_then(|d| d.get(key)) {
                one.set("default", d.clone());
            }
            params.set(key, one);
        }
        r.set("params", params);
        if let Some(items) = entry.and_then(|e| e.get("items")) {
            r.set("arrayEntryKeys", items.clone());
        }
        if keys.is_empty() {
            r.set("note", Value::str("this component reads no params of its own; only the shared ones apply"));
        }
    }
    if let Some(notes) = params_doc(component_id) {
        r.set("notes", Value::str(notes));
    }
    if component_id.starts_with("codeOverlay_") {
        r.set("frame", Value::str(FRAME_DOC));
        r.set("toolkit", toolkit_table().clone());
    }
    r.set("shared", Value::str(SHARED_DOC));
    r
}

/// What kind of value a param name holds, from the naming the renderers share.
fn param_type(key: &str) -> &'static str {
    let lower = key.to_lowercase();
    if lower.contains("color") || lower.contains("colour") || key == "background" {
        "hex colour"
    } else if matches!(key, "items" | "rows" | "list" | "lines" | "seats" | "scenes" | "colors" | "palette" | "steps" | "columns" | "nodes" | "links") {
        "array"
    } else if matches!(key, "text" | "title" | "subtitle" | "label" | "sublabel" | "caption" | "prefix" | "suffix" | "fontFamily" | "style" | "src" | "url" | "image" | "photo" | "chapter" | "kicker") {
        "string"
    } else if matches!(key, "from" | "to") {
        "number or {x, y}"
    } else {
        "number"
    }
}

/// Params this component's renderer never reads: a typo or a guess that would
/// otherwise change nothing on screen without a word. Empty for project-local
/// ids and for drawings (params.code / scene / svgLayers take their own).
pub fn unread_params(component_id: &str, params: &Value) -> Vec<String> {
    let (Some(keys), Some(entries)) = (param_keys(component_id), params.as_object()) else {
        return Vec::new();
    };
    if entries.iter().any(|(k, _)| DRAWING_PARAMS.contains(&k.as_str())) {
        return Vec::new();
    }
    entries
        .iter()
        .map(|(k, _)| k.as_str())
        .filter(|k| !keys.contains(k) && !SHARED_PARAMS.contains(k))
        .map(str::to_string)
        .collect()
}

/// The warning for `unread_params`, naming what the component does read.
pub fn unread_params_warning(component_id: &str, unread: &[String]) -> String {
    let keys = param_keys(component_id).unwrap_or_default();
    let reads = if keys.is_empty() { "no params of its own".to_string() } else { keys.join(", ") };
    format!(
        "{component_id} does not read params.{} — it changes nothing on screen ({component_id} reads: {reads}; shared: position, animate)",
        unread.join(", params.")
    )
}

/// The `notFound` message add_component produces, listing the known ids.
pub fn not_found_message(component_id: &str) -> String {
    let mut ids = all_ids();
    ids.sort_unstable();
    format!(
        "no component '{component_id}' (known: {} — list_components with a componentId for its params; codeOverlay_<slug> for your code overlays)",
        ids.join(", ")
    )
}

/// `#RRGGBB[AA]` — the documented param colour format.
pub fn is_hex_color(v: &Value) -> bool {
    let Some(s) = v.as_str() else {
        return false;
    };
    let b = s.as_bytes();
    (s.len() == 7 || s.len() == 9) && b[0] == b'#' && b[1..].iter().all(|c| c.is_ascii_hexdigit())
}

/// The params-level checks every component shares: colour params must be hex,
/// `position` must sit inside the frame (0–1 both axes).
pub fn check_common_params(params: &Value, issues: &mut Vec<(String, String)>) {
    let Some(entries) = params.as_object() else {
        return;
    };
    for (key, value) in entries {
        let looks_like_color = key.to_lowercase().contains("color") || key.to_lowercase().contains("colour");
        if looks_like_color && !value.is_null() {
            if let Some(s) = value.as_str() {
                if !is_hex_color(value) {
                    issues.push((
                        format!("params.{key}"),
                        format!("'{s}' must be a hex color (#RRGGBB or #RRGGBBAA)"),
                    ));
                }
            }
        }
        if key == "animate" {
            for (side, known) in [("in", ANIMATE_IN), ("out", ANIMATE_OUT)] {
                if let Some(name) = value.get(side).and_then(Value::as_str) {
                    if !known.contains(&name) {
                        issues.push((
                            format!("params.animate.{side}"),
                            format!("'{name}' is not an animation (one of: {})", known.join(", ")),
                        ));
                    }
                }
            }
        }
        if key == "position" {
            if let Some(pos) = value.as_object() {
                for axis in ["x", "y"] {
                    if let Some(v) = pos.iter().find(|(k, _)| k == axis).map(|(_, v)| v) {
                        if let Some(n) = v.as_f64() {
                            if !(0.0..=1.0).contains(&n) {
                                issues.push((
                                    "params.position".into(),
                                    format!("{axis} must be 0–1 of the frame (got {n})"),
                                ));
                            }
                        }
                    }
                }
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn catalog_contains_the_documented_builtins() {
        for id in ["lowerThird", "captions", "kineticWords", "numberCounter", "punchIn",
                   "lottieSubscribe", "transitionCrossfade", "maskBlur", "spotlight"] {
            assert!(exists(id), "{id}");
        }
        assert!(exists("codeOverlay_anything"));
        assert!(exists("htmlOverlay_anything"));
        let html = describe("htmlOverlay_intro");
        let notes = html.get("notes").and_then(Value::as_str).unwrap();
        for needle in ["params.html", "params.css", "data-at", "--since", "transitions are off"] {
            assert!(notes.contains(needle), "the HTML scene notes miss {needle}");
        }
        assert!(html.get("toolkit").is_none(), "an HTML scene has no drawing toolkit");
        assert!(unread_params("htmlOverlay_intro", &Value::parse(r#"{"html": "<b>a</b>", "css": "b{}"}"#).unwrap()).is_empty());
        assert!(!exists("doesNotExist"));
        assert!(not_found_message("nope").contains("lowerThird"));
    }

    #[test]
    fn catalog_carries_the_extra_component_pack() {
        let ids = all_ids();
        assert_eq!(ids.len(), 613, "68 original + 232 pack + 300 pack 3 components + the conversation and story scenes + 11 showpieces");
        let mut sorted = ids.clone();
        sorted.sort_unstable();
        for pair in sorted.windows(2) {
            assert_ne!(pair[0], pair[1], "duplicate component id '{}'", pair[0]);
        }
        for id in [
            "textReveal", "karaokeCaption", "pieChart", "phoneMockup", "bounceBall",
            "auroraBackground", "filmGrain", "transitionIris", "echoTitle", "captionBox",
            "candlestickChart", "clockFace", "vortexSpiral", "hexTunnelBackground", "retroTv",
            "transitionShutter", "cameraShake", "lottieCheckmark",
            "cinematicTitle", "captionKaraokeBar", "wafflePercent", "heroBanner",
            "particleFountain", "vaporwaveBackground", "anamorphicFlare",
            "transitionStarWipe", "cameraBreathe", "lottieRocketLaunch", "dataLeaderboard",
        ] {
            assert!(exists(id), "{id}");
            assert!(category_of(id).is_some(), "{id} has no category");
        }
    }

    #[test]
    fn every_catalog_id_documents_the_params_its_renderer_reads() {
        for id in all_ids() {
            assert!(param_keys(id).is_some(), "{id} has no entry in component-params.json (run screenwords dev param-docs)");
        }
        // What the renderers really read — the cases the catalog used to hide.
        let pill = param_keys("badgePill").unwrap();
        assert!(pill.contains(&"textScale") && pill.contains(&"text"), "{pill:?}");
        assert!(!pill.contains(&"size"), "badgePill never reads size");
        assert!(param_keys("kickerTitle").unwrap().contains(&"size"));
        assert!(param_keys("titleCard").unwrap().contains(&"titleColor"));
        let pie = describe("pieChart");
        assert!(pie.get("arrayEntryKeys").and_then(|a| a.get("items")).is_some(), "pieChart items are undocumented");
        assert_eq!(describe("punchIn").get("params").and_then(|p| p.get("scale")).and_then(|s| s.get("default")).and_then(Value::as_f64), Some(1.35));
        assert!(describe("badgePill").get("shared").and_then(Value::as_str).unwrap().contains("slideLeft"));
        assert!(describe("story").get("notes").is_some(), "the hand-written notes are kept");
    }

    #[test]
    fn a_code_overlay_is_told_the_whole_toolkit() {
        let d = describe("codeOverlay_intro");
        let toolkit = d.get("toolkit").expect("the toolkit is listed");
        // Functions a film reached for and, not knowing they existed, wrote
        // again by hand: colour mixing, a halo, drifting motes, a row layout.
        for (name, call) in [("mix", "mix(a, b, q)"), ("fx.glow", "fx.glow(ctx, o)"), ("fx.dust", "fx.dust(ctx, o)"), ("layout.row", "layout.row(n, area, gap)"), ("image", "image(ctx, src, x, y, w, h, o)"), ("text", "text(ctx, s, x, y, o)")] {
            let entry = toolkit.get(name).unwrap_or_else(|| panic!("{name} is not listed"));
            assert_eq!(entry.get("call").and_then(Value::as_str), Some(call));
            assert!(entry.get("doc").and_then(Value::as_str).is_some_and(|doc| doc.len() > 10), "{name} has no description");
        }
        assert!(toolkit.as_object().unwrap().len() >= 59);
        // Everything the frame object defines is in the frame note.
        let source = include_str!("assets/components/19-base.js");
        let from = source.find("const sw = Object.assign({}, SWDraw, {").expect("the frame object");
        let literal = &source[from..from + source[from..].find("\n      });").expect("its end")];
        let frame = d.get("frame").and_then(Value::as_str).unwrap();
        for key in ["prog", "enter", "dur", "localTime", "time", "W", "H", "theme", "words", "boxes", "boxOf", "safe", "wordStart", "since", "character", "cast", "speakerAt", "svgLayers", "drawScene"] {
            assert!(literal.contains(key), "the frame object no longer defines {key}");
            assert!(frame.contains(key), "the frame note does not mention {key}");
        }
        // A built-in component is not handed the toolkit it cannot use.
        assert!(describe("badgePill").get("toolkit").is_none());
    }

    #[test]
    fn the_params_file_matches_the_renderers() {
        // Regenerate from the component modules and compare.
        crate::devtools::must_pass("param-docs", &["--check"]);
    }

    #[test]
    fn unread_params_and_unknown_animations_are_reported() {
        // The mistakes a real session made: size on a pill, an invented animation.
        let params = Value::parse(r#"{"text": "1 Metni yazar", "size": 58, "width": 760, "position": {"x": 0.5, "y": 0.3}}"#).unwrap();
        assert_eq!(unread_params("badgePill", &params), vec!["size".to_string(), "width".to_string()]);
        let warning = unread_params_warning("badgePill", &["size".to_string()]);
        assert!(warning.contains("params.size") && warning.contains("textScale"), "{warning}");
        assert!(unread_params("badgePill", &Value::parse(r#"{"text": "a", "textScale": 2}"#).unwrap()).is_empty());
        // A drawing and a project-local id take whatever their code reads.
        assert!(unread_params("badgePill", &Value::parse(r#"{"code": "ctx.fillRect(0,0,1,1)", "mine": 1}"#).unwrap()).is_empty());
        assert!(unread_params("codeOverlay_intro", &Value::parse(r#"{"anything": 1}"#).unwrap()).is_empty());

        let mut issues = Vec::new();
        check_common_params(&Value::parse(r#"{"animate": {"in": "slideUp", "duration": 0.35}}"#).unwrap(), &mut issues);
        assert_eq!(issues.len(), 1, "{issues:?}");
        assert!(issues[0].0 == "params.animate.in" && issues[0].1.contains("rise"), "{issues:?}");
        issues.clear();
        check_common_params(&Value::parse(r#"{"animate": {"in": "rise", "out": "sink"}}"#).unwrap(), &mut issues);
        assert!(issues.is_empty(), "{issues:?}");
    }

    #[test]
    fn color_and_position_checks() {
        let mut v = Value::obj();
        v.set("accentColor", Value::str("#FFD60A"));
        let mut issues = Vec::new();
        check_common_params(&v, &mut issues);
        assert!(issues.is_empty());

        let mut bad = Value::obj();
        bad.set("accentColor", Value::str("yellow"));
        bad.set("position", Value::parse(r#"{"x": 1.4, "y": 0.5}"#).unwrap());
        check_common_params(&bad, &mut issues);
        assert_eq!(issues.len(), 2, "{issues:?}");
    }
}
