<svg xmlns="http://www.w3.org/2000/svg" width="512" height="512" viewBox="0 0 512 512">
  <title>Refect Dark</title>
  <desc>A persimmon-vermilion ink seal with a cream hairline border and four dotted equalizer columns in the theme's paper color, with a hard shadow.</desc>
  <defs>
    <linearGradient id="seal" x1="0" y1="0" x2="1" y2="1">
      <stop stop-color="{{ icon_orange }}"/><stop offset="1" stop-color="{{ icon_red }}"/>
    </linearGradient>
  </defs>
  <g transform="translate(256 256) scale(1.16) translate(-256 -256)">
    <!-- The seal; one hard shadow, as Hype's slides. -->
    <rect x="76" y="76" width="360" height="360" rx="86" fill="{{ icon_shadow }}" opacity=".55" transform="translate(0 9)"/>
    <rect x="76" y="76" width="360" height="360" rx="86" fill="url(#seal)"/>
    <rect x="76" y="76" width="360" height="360" rx="86" fill="none" stroke="{{ icon_paper }}" stroke-opacity=".55" stroke-width="4"/>
    <!-- A fine cream hairline inset like a stamped seal border. -->
    <rect x="103" y="103" width="306" height="306" rx="63" fill="none" stroke="{{ icon_paper }}" stroke-opacity=".42" stroke-width="5"/>
    <!-- Four dotted columns rising like an equalizer, bottom aligned on the seal. -->
    <g transform="translate(256 266) scale(.88) translate(-256 -266)">
      <g fill="{{ icon_paper }}">
        <rect x="166" y="372" width="36" height="36" rx="12"/>
        <rect x="166" y="326" width="36" height="36" rx="12"/>
        <rect x="166" y="280" width="36" height="36" rx="12"/>
        <rect x="214" y="372" width="36" height="36" rx="12"/>
        <rect x="214" y="326" width="36" height="36" rx="12"/>
        <rect x="214" y="280" width="36" height="36" rx="12"/>
        <rect x="214" y="234" width="36" height="36" rx="12"/>
        <rect x="214" y="188" width="36" height="36" rx="12"/>
        <rect x="262" y="372" width="36" height="36" rx="12"/>
        <rect x="262" y="326" width="36" height="36" rx="12"/>
        <rect x="262" y="280" width="36" height="36" rx="12"/>
        <rect x="262" y="234" width="36" height="36" rx="12"/>
        <rect x="310" y="372" width="36" height="36" rx="12"/>
        <rect x="310" y="326" width="36" height="36" rx="12"/>
        <rect x="310" y="280" width="36" height="36" rx="12"/>
        <rect x="310" y="234" width="36" height="36" rx="12"/>
        <rect x="310" y="188" width="36" height="36" rx="12"/>
        <rect x="310" y="142" width="36" height="36" rx="12"/>
      </g>
    </g>
  </g>
</svg>
