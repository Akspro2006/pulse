// Shrinks the screen to one small picture: every pixel is the average of its part of the screen.
// 64 looks a pixel, each between four pixels of the screen, so 256 pixels count.
// Built by build.py (vs_4_0, ps_4_0); Pulse carries the result.
Texture2D<float4> screen : register(t0);
SamplerState between : register(s0);

struct Corner {
    float4 at : SV_Position;
    float2 uv : TEXCOORD0;
};

// one triangle that covers everything
Corner vs(uint i : SV_VertexID) {
    Corner c;
    c.uv = float2((i << 1) & 2, i & 2);
    c.at = float4(c.uv * float2(2, -2) + float2(-1, 1), 0, 1);
    return c;
}

float4 ps(Corner c) : SV_Target {
    float2 part = float2(ddx(c.uv.x), ddy(c.uv.y));
    float3 sum = 0;
    [loop] for (uint i = 0; i < 64; i++)
        sum += screen.SampleLevel(between, c.uv + part * ((float2(i % 8, i / 8) + 0.5) / 8 - 0.5), 0).rgb;
    return float4(sum / 64, 1);
}
