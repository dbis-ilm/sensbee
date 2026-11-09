<a id="ref-auth"></a>

# Authentication & Authorization

To access endpoints that require authorized access the request must provide a valid Authorization Token.
The existence of a token is checked in the following locations and given order:

A cookie with the name sensbee_session.

An authorization header in the form of a [Bearer Token](https://swagger.io/docs/specification/v3_0/authentication/bearer-authentication/).

Or via the jwt query parameter.

More details about the implementation can be found in sensor_mgmt/authentication/jwt_auth.rs.

Generating this token can be done via the following methods:

## Authentication

To authenticate a user we use [OpenID Connect](https://openid.net/developers/how-connect-works).

You can also use any other OIDC server by simply providing its credentials.
Once OIDC credentials have been created add them to the [Server Configuration](config.md#config).

### DBIS Authentik

For projects at TU Ilmenau we provide a ready to use Authentik based OIDC upon request.

### Google’s OIDC

Any project can also use Google’s OpenIC Connect. A guide on how to set it up can be found here:
[https://developers.google.com/identity/openid-connect/openid-connect](https://developers.google.com/identity/openid-connect/openid-connect)

## Guest Access

The [SensBee Management Interface](../user-guide/sbmi.md#sbmi) allows accessing public endpoints by using the “Guest Access” button on the login screen.
To switch to an authorized session use the red reload button to clear all session related data from local storage.
