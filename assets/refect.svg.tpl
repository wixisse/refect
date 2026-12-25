<svg xmlns="http://www.w3.org/2000/svg" width="512" height="512" viewBox="0 0 512 512">
  <title>Refect</title>
  <desc>Refect's four dotted equalizer columns in the theme's main color, on a rounded body tile with a hard shadow.</desc>
  <defs>
    <linearGradient id="main" gradientUnits="userSpaceOnUse" x1="130" y1="400" x2="370" y2="140">
      <stop stop-color="{{ icon_main }}"/>
      <stop offset="1" stop-color="{{ icon_main_end }}"/>
    </linearGradient>
  </defs>
  <g transform="translate(256 256) scale(1.2) translate(-256 -256)">
    <!-- The tile; one hard shadow, as Hype's slides. -->
    <rect x="76" y="76" width="360" height="360" rx="56" fill="{{ icon_shadow }}" transform="translate(0 8)"/>
    <rect x="76" y="76" width="360" height="360" rx="56" fill="{{ icon_body }}" stroke="{{ icon_edge }}" stroke-width="6"/>
    <!-- Four dotted columns rising like an equalizer, bottom aligned on the tile. -->
    <g fill="url(#main)">
      <rect x="152" y="374" width="34" height="34" rx="10"/><rect x="152" y="330" width="34" height="34" rx="10"/><rect x="152" y="286" width="34" height="34" rx="10"/>
      <rect x="210" y="374" width="34" height="34" rx="10"/><rect x="210" y="330" width="34" height="34" rx="10"/><rect x="210" y="286" width="34" height="34" rx="10"/><rect x="210" y="242" width="34" height="34" rx="10"/><rect x="210" y="198" width="34" height="34" rx="10"/>
      <rect x="268" y="374" width="34" height="34" rx="10"/><rect x="268" y="330" width="34" height="34" rx="10"/><rect x="268" y="286" width="34" height="34" rx="10"/><rect x="268" y="242" width="34" height="34" rx="10"/>
      <rect x="326" y="374" width="34" height="34" rx="10"/><rect x="326" y="330" width="34" height="34" rx="10"/><rect x="326" y="286" width="34" height="34" rx="10"/><rect x="326" y="242" width="34" height="34" rx="10"/><rect x="326" y="198" width="34" height="34" rx="10"/><rect x="326" y="154" width="34" height="34" rx="10"/>
    </g>
  </g>
</svg>
