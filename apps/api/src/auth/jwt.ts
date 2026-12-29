import { SignJWT, jwtVerify } from "jose";

import { config } from "../env";

const secret = new TextEncoder().encode(config.jwtSecret);

export interface JwtPayload {
  caregiver?: boolean;
  sub: string;
  email: string;
}

export const signToken = (
  userId: string,
  email: string,
  caregiver = true
): Promise<string> =>
  new SignJWT({ caregiver, email })
    .setProtectedHeader({ alg: "HS256" })
    .setSubject(userId)
    .setIssuedAt()
    .setExpirationTime("15m")
    .sign(secret);

export const verifyToken = async (
  token: string
): Promise<JwtPayload | null> => {
  try {
    const { payload } = await jwtVerify(token, secret);
    return {
      caregiver: payload.caregiver === true,
      email: payload.email as string,
      sub: payload.sub as string,
    };
  } catch {
    return null;
  }
};
